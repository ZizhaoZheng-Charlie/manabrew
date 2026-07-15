import { getPlatform } from "@/platform";
import { getHostedAiServerConnectionDefaults } from "@/config/webRuntimeConfig";
import { createRoomRelayEnvelope, SELF_HOSTED_NODE_RELAY_PROTOCOL } from "@/game/roomRelay";
import { usePreferencesStore } from "@/stores/usePreferencesStore";
import { useServerStore } from "@/stores/useServerStore";
import type { GameFormat, GameStartedPayload, RoomInfo, RoomListPayload } from "@/types/server";
import type { Deck } from "@/protocol/deck";

/**
 * Launches Diana's four-seat Commander pod:
 *   seat 0 — the human (this client)
 *   seat 1 — Diana's remote strategist
 *   seat 2 — enhanced-forge controller A
 *   seat 3 — enhanced-forge controller B
 *
 * Rooms are located by the {@code diana-pod} slug and are hidden from the public
 * lobby. Every seat's decks and Commander strategy profiles are attached to the
 * `spawnBot` envelope so the node can wire the correct controllers.
 */

const DIANA_POD_ROOM_SLUG = "diana-pod";
const DIANA_POD_JOIN_TIMEOUT_MS = 30_000;

export interface DianaSeatSpec {
  seatController: "human" | "remote-strategist" | "enhanced-forge";
  deck: Deck;
  commanderName: string | null;
  /**
   * Immutable strategy profile from the deck-lab. Optional for the human seat.
   * Required for `enhanced-forge` seats — the enhanced controller falls back to
   * archetype-neutral behaviour without one, which flattens the AI's play.
   */
  strategyProfile?: DianaStrategyProfileDto | null;
}

export interface DianaStrategyProfileDto {
  deckName: string;
  archetype:
    | "aggro"
    | "tokens"
    | "voltron"
    | "value_midrange"
    | "control"
    | "aristocrats_reanimator"
    | "combo";
  commanderName: string;
  partnerCommanderName?: string;
  bracket: 2 | 3;
  roles: Record<string, string[]>;
  protectedPieces: string[];
  winLines: string[][];
}

export interface DianaPodLaunch {
  playerOrder: string[];
  decks: Deck[];
  commanderNames: Array<string | null>;
  humanSeatIndex: number;
  startingLife: number;
}

export async function startDianaPod(seats: DianaSeatSpec[]): Promise<DianaPodLaunch> {
  if (seats.length !== 4) {
    throw new Error("Diana's pod requires exactly four seats (human, strategist, 2 × enhanced-forge).");
  }
  const human = seats.find((s) => s.seatController === "human");
  if (!human) throw new Error("Diana's pod requires a human seat.");

  const platform = getPlatform();
  if (!platform.server) {
    throw new Error("Diana pod play requires a multiplayer server.");
  }

  await ensureServerConnection();
  const username = useServerStore.getState().username;
  if (!username) throw new Error("Diana pod play requires a server username.");

  const room = await findDianaRoom();
  return joinDianaRoomAndPlay(room.room_id, username, seats, human);
}

async function joinDianaRoomAndPlay(
  roomId: string,
  username: string,
  seats: DianaSeatSpec[],
  human: DianaSeatSpec,
): Promise<DianaPodLaunch> {
  const platform = getPlatform();
  if (!platform.server) {
    throw new Error("Diana pod play requires a multiplayer server.");
  }

  await leaveCurrentRoomIfNeeded(roomId);
  await platform.server.joinRoom({ roomId });
  await waitForRoom((next) => next.room_id === roomId && hasPlayer(next, username));

  await platform.server.setDeckSelection({
    deckName: human.deck.name || "Player Deck",
    deck: human.deck,
    commanderName: human.commanderName,
    avatar: usePreferencesStore.getState().customAvatar,
  });
  await platform.server.setReady({ ready: true });

  // Spawn Diana + the two enhanced-forge seats via a single relay envelope so
  // the node can wire them atomically.
  await platform.server.sendRoomMessage(
    createRoomRelayEnvelope({
      protocol: SELF_HOSTED_NODE_RELAY_PROTOCOL,
      roomId,
      payload: {
        type: "spawnDianaPod",
        humanUsername: username,
        seats: seats.map((seat) => ({
          seatController: seat.seatController,
          deck: {
            deckName: seat.deck.name || "Diana Pod Deck",
            deck: seat.deck,
            commanderName: seat.commanderName,
          },
          strategyProfile: seat.strategyProfile ?? null,
        })),
      },
    }),
  );

  await waitForRoom(
    (next) =>
      next.room_id === roomId &&
      next.players.length === 4 &&
      next.players.every((p) => p.connected && p.ready && !!p.selected_deck_name),
  );

  const gameStarted = waitForGameStarted(roomId);
  await platform.server.startGame({ format: "Commander" as GameFormat });
  const payload = await gameStarted;
  const humanIndex = payload.player_order.indexOf(username);
  if (humanIndex < 0) {
    throw new Error("Diana pod started without the human player.");
  }

  return {
    playerOrder: payload.player_order,
    decks: payload.player_order.map((playerName) => {
      const entry = payload.player_decks.find((d) => d.username === playerName);
      return entry?.deck ?? emptyDeck(playerName);
    }),
    commanderNames: payload.player_order.map((playerName) => {
      const entry = payload.player_decks.find((d) => d.username === playerName);
      return entry?.commander_name ?? null;
    }),
    humanSeatIndex: humanIndex,
    startingLife: payload.starting_life,
  };
}

async function findDianaRoom(): Promise<RoomInfo> {
  const rooms = await fetchRooms();
  const room = rooms.find(
    (candidate) =>
      candidate.hosted &&
      candidate.status === "Lobby" &&
      candidate.max_players === 4 &&
      candidate.players.length < 4 &&
      // The diana-pod node advertises its room via the slug when it's hidden,
      // but exposes it through the private list to clients that ask by name.
      (candidate.name === DIANA_POD_ROOM_SLUG || candidate.name.includes(DIANA_POD_ROOM_SLUG)),
  );
  if (!room) {
    throw new Error("No Diana pod room is available. Start the diana-pod compose profile.");
  }
  return room;
}

async function fetchRooms(): Promise<RoomInfo[]> {
  const server = getPlatform().server;
  if (!server) return [];
  const listed = waitForEvent<RoomListPayload>("server:room_list");
  await server.listRooms();
  return (await listed).rooms;
}

async function ensureServerConnection(): Promise<void> {
  const server = getPlatform().server;
  if (!server) throw new Error("Diana pod play requires a multiplayer server.");

  const state = useServerStore.getState();
  if (state.connected) return;

  const prefs = usePreferencesStore.getState();
  const serverDefaults = getHostedAiServerConnectionDefaults();
  const username = prefs.serverUsername || serverDefaults.username || defaultHostedUsername();
  const auth = waitForEvent<{ success: boolean; error: string | null }>("server:auth_result");
  await server.connect({
    host: serverDefaults.host,
    port: serverDefaults.port,
    username,
    password: prefs.serverPassword || serverDefaults.password,
  });
  const result = await auth;
  if (!result.success) {
    throw new Error(result.error ?? "Server authentication failed.");
  }
  useServerStore.setState({
    connected: true,
    connecting: false,
    error: null,
    username,
  });
}

async function leaveCurrentRoomIfNeeded(targetRoomId: string): Promise<void> {
  const server = getPlatform().server;
  const currentRoom = useServerStore.getState().currentRoom;
  if (!server || !currentRoom || currentRoom.room_id === targetRoomId) return;
  await server.leaveRoom();
  useServerStore.setState({ currentRoom: null });
}

function hasPlayer(room: RoomInfo, username: string): boolean {
  return room.players.some((player) => player.username === username);
}

function waitForRoom(predicate: (room: RoomInfo) => boolean): Promise<RoomInfo> {
  return waitForEvent<{ room: RoomInfo }, RoomInfo>("server:room_update", (payload) =>
    predicate(payload.room) ? payload.room : null,
  );
}

function waitForGameStarted(roomId: string): Promise<GameStartedPayload> {
  return waitForEvent<GameStartedPayload>("server:game_started", (payload) =>
    payload.room_id === roomId ? payload : null,
  );
}

function waitForEvent<TPayload, TResult = TPayload>(
  eventName: string,
  select?: (payload: TPayload) => TResult | null,
  timeoutMs: number = DIANA_POD_JOIN_TIMEOUT_MS,
): Promise<TResult> {
  const platform = getPlatform();
  return new Promise((resolve, reject) => {
    const timer = setTimeout(() => {
      cleanup();
      reject(new Error(`Timed out waiting for ${eventName}.`));
    }, timeoutMs);
    const unlisten = platform.events?.on?.(eventName, (payload: TPayload) => {
      const value = select ? select(payload) : (payload as unknown as TResult);
      if (value !== null && value !== undefined) {
        cleanup();
        resolve(value as TResult);
      }
    });
    const cleanup = () => {
      clearTimeout(timer);
      unlisten?.();
    };
  });
}

function emptyDeck(name: string): Deck {
  return {
    name,
    mainboard: [],
    sideboard: [],
    commanders: [],
    planes: [],
    schemes: [],
    conspiracies: [],
    dungeons: [],
    variants: [],
  } as unknown as Deck;
}

function defaultHostedUsername(): string {
  return `charlie-${Math.random().toString(36).slice(2, 8)}`;
}
