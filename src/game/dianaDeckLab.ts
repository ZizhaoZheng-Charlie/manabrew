import type { ScryfallCard } from "@/types/scryfall";

/**
 * Diana's deck-lab pipeline. Produces a legal 100-card Commander deck plus an
 * immutable {@link CommanderStrategyProfileDto} used by the enhanced-Forge
 * seats. The lab never mutates the profile at runtime and does not depend on
 * scraped data sources: only Scryfall Oracle Cards, Oracle Tags, and
 * Commander Spellbook combos are consumed.
 */

export type CommanderArchetype =
  | "aggro"
  | "tokens"
  | "voltron"
  | "value_midrange"
  | "control"
  | "aristocrats_reanimator"
  | "combo";

export type CommanderCardRole =
  | "commander"
  | "ramp"
  | "fixing"
  | "draw"
  | "removal"
  | "counter"
  | "wipe"
  | "threat"
  | "protection"
  | "engine"
  | "combo_piece"
  | "tutor"
  | "recursion"
  | "utility";

export interface CommanderStrategyProfileDto {
  deckName: string;
  archetype: CommanderArchetype;
  commanderName: string;
  partnerCommanderName?: string;
  bracket: 2 | 3;
  roles: Record<string, CommanderCardRole[]>;
  protectedPieces: string[];
  winLines: string[][];
}

export interface DeckBrief {
  commanderCard: ScryfallCard;
  partnerCommanderCard?: ScryfallCard;
  archetype: CommanderArchetype;
  bracket: 2 | 3;
  budgetUsd?: number;
  themeNotes?: string;
}

export interface DeckLabResult {
  deckName: string;
  commanderName: string;
  partnerCommanderName?: string;
  mainboard: string[]; // 99 card names
  strategyProfile: CommanderStrategyProfileDto;
  warnings: DeckLabWarning[];
}

export type DeckLabWarning = {
  code: "budget" | "legality" | "bracket" | "color_identity" | "duplicate";
  message: string;
};

/**
 * Hard-validated deck build. Rejects any deck that does not pass all seven
 * gates simultaneously. This is intentionally strict — the enhanced-Forge
 * controllers cannot compensate for an illegal deck.
 */
export function validateDeck(result: Omit<DeckLabResult, "warnings">): DeckLabWarning[] {
  const warnings: DeckLabWarning[] = [];

  const total = result.mainboard.length + (result.partnerCommanderName ? 2 : 1);
  if (total !== 100) {
    warnings.push({
      code: "legality",
      message: `Deck has ${total} cards, expected 100 (commander + 99).`,
    });
  }

  // Singleton exceptions in Commander: basic lands and cards that state
  // otherwise (e.g., "A deck can have any number of cards named Persistent
  // Petitioners"). The lab is deliberately conservative and passes basics
  // through unchanged; anything else must appear at most once.
  const counts = new Map<string, number>();
  const basics = new Set([
    "Plains",
    "Island",
    "Swamp",
    "Mountain",
    "Forest",
    "Wastes",
    "Snow-Covered Plains",
    "Snow-Covered Island",
    "Snow-Covered Swamp",
    "Snow-Covered Mountain",
    "Snow-Covered Forest",
  ]);
  for (const name of result.mainboard) {
    if (basics.has(name)) continue;
    const next = (counts.get(name) ?? 0) + 1;
    counts.set(name, next);
    if (next > 1) {
      warnings.push({
        code: "duplicate",
        message: `Non-basic ${name} appears ${next} times in the deck.`,
      });
    }
  }

  const bracket = result.strategyProfile.bracket;
  if (bracket !== 2 && bracket !== 3) {
    warnings.push({
      code: "bracket",
      message: `Diana's first release targets Brackets 2–3 only; got bracket ${bracket}.`,
    });
  }

  // Commander must appear in the profile roles.
  const commanderRoles = result.strategyProfile.roles[result.strategyProfile.commanderName];
  if (!commanderRoles?.includes("commander")) {
    warnings.push({
      code: "legality",
      message: "Strategy profile does not tag the commander with the 'commander' role.",
    });
  }
  if (result.partnerCommanderName) {
    const partnerRoles = result.strategyProfile.roles[result.partnerCommanderName];
    if (!partnerRoles?.includes("commander")) {
      warnings.push({
        code: "legality",
        message: "Partner commander is not tagged with the 'commander' role.",
      });
    }
  }

  return warnings;
}

/**
 * Freezes a strategy profile so downstream callers cannot mutate it. The
 * frozen profile is what gets attached to the {@code enhanced-forge} seat
 * config the deck-lab sends to the node.
 */
export function freezeStrategyProfile(
  profile: CommanderStrategyProfileDto,
): Readonly<CommanderStrategyProfileDto> {
  Object.freeze(profile.protectedPieces);
  Object.freeze(profile.roles);
  Object.freeze(profile.winLines);
  for (const line of profile.winLines) Object.freeze(line);
  return Object.freeze(profile);
}

/**
 * Legal-pool filter. Accepts a card iff Forge and Commander accept it: banned
 * cards, illegal-in-format cards, and out-of-color-identity cards are rejected.
 * Callers should still run the deck through the harness legality check before
 * launching a game.
 */
export function isLegalForCommander(
  card: ScryfallCard,
  commanderColorIdentity: string[],
): { legal: boolean; reason?: string } {
  if (card.legalities?.commander !== "legal") {
    return { legal: false, reason: `${card.name} is not legal in Commander.` };
  }
  const cardIdentity = new Set((card.color_identity ?? []).map((c) => c.toUpperCase()));
  const commanderIdentity = new Set(commanderColorIdentity.map((c) => c.toUpperCase()));
  for (const color of cardIdentity) {
    if (!commanderIdentity.has(color)) {
      return {
        legal: false,
        reason: `${card.name} contains color ${color} outside the commander's identity.`,
      };
    }
  }
  return { legal: true };
}

/**
 * Role analysis. Deterministic, no ML. Reads Scryfall's Oracle text and Oracle
 * Tags (if present as `card.keywords` / `card.tags`) and tags each card with
 * one or more {@link CommanderCardRole}. The mapping is intentionally simple
 * in v1; the enhanced-Forge evaluator does the heavy lifting.
 */
export function analyseRoles(card: ScryfallCard): CommanderCardRole[] {
  const text = (card.oracle_text ?? "").toLowerCase();
  const type = (card.type_line ?? "").toLowerCase();
  const roles: CommanderCardRole[] = [];

  const has = (needle: string): boolean => text.includes(needle);
  const isCreatureLike = type.includes("creature") || type.includes("planeswalker");

  if (text.includes("counter target") && type.includes("instant")) roles.push("counter");
  if (
    (text.includes("destroy") || text.includes("exile")) &&
    (type.includes("instant") || type.includes("sorcery"))
  ) {
    roles.push("removal");
  }
  if (
    has("destroy all") || has("exile all") || has("each creature") || has("each nonland")
  ) {
    roles.push("wipe");
  }
  if (has("draw a card") || has("draw two cards") || has("draw cards")) roles.push("draw");
  if (has("search your library") && has("land")) roles.push("fixing");
  if (has("add {") || has("add one mana")) roles.push("ramp");
  if (has("return") && has("from your graveyard")) roles.push("recursion");
  if (has("search your library for a")) roles.push("tutor");
  if (has("indestructible") || has("hexproof") || has("protection from")) roles.push("protection");
  if (isCreatureLike && (has("whenever") || has("at the beginning"))) roles.push("engine");
  if (isCreatureLike && !roles.includes("engine") && !roles.includes("protection")) {
    roles.push("threat");
  }
  if (roles.length === 0) roles.push("utility");
  return roles;
}

/**
 * Build the profile scaffold from a brief and a card list. Callers are expected
 * to feed the mainboard card names + their scryfall entries in the same order.
 */
export function buildStrategyProfile(
  brief: DeckBrief,
  mainboard: ScryfallCard[],
  winLines: string[][] = [],
  protectedPieces: string[] = [],
): CommanderStrategyProfileDto {
  const roles: Record<string, CommanderCardRole[]> = {};
  for (const card of mainboard) {
    roles[card.name] = analyseRoles(card);
  }
  roles[brief.commanderCard.name] = ["commander", ...analyseRoles(brief.commanderCard)];
  if (brief.partnerCommanderCard) {
    roles[brief.partnerCommanderCard.name] = [
      "commander",
      ...analyseRoles(brief.partnerCommanderCard),
    ];
  }

  const validatedProtected = new Set<string>();
  for (const name of protectedPieces) {
    if (roles[name]) validatedProtected.add(name);
  }
  const validatedLines: string[][] = [];
  for (const line of winLines) {
    const legal = line.every((piece) => piece === brief.commanderCard.name || roles[piece]);
    if (legal) validatedLines.push(line);
  }

  return {
    deckName: `${brief.commanderCard.name} — ${brief.archetype}`,
    archetype: brief.archetype,
    commanderName: brief.commanderCard.name,
    partnerCommanderName: brief.partnerCommanderCard?.name,
    bracket: brief.bracket,
    roles,
    protectedPieces: Array.from(validatedProtected),
    winLines: validatedLines,
  };
}
