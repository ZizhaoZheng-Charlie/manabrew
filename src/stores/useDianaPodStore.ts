import { create } from "zustand";

import type { DianaPodSeatStatus } from "@/components/diana/DianaPodBanner";

/**
 * Lightweight store for the diana-pod overlay. The pod node updates seat
 * statuses and announcements through the relay; the store exposes them to the
 * banner so the UI never has to poll.
 */
export interface DianaAnnouncement {
  requestId: string;
  seatId: string;
  seatName: string;
  actionLabel: string;
  usedFallback: boolean;
  publishedAtMs: number;
}

export interface DianaPodStoreState {
  active: boolean;
  seats: DianaPodSeatStatus[];
  announcements: DianaAnnouncement[];
  reconnecting: boolean;
  providerLabel: string;
  setActive(active: boolean): void;
  setSeats(seats: DianaPodSeatStatus[]): void;
  updateSeat(seat: DianaPodSeatStatus): void;
  pushAnnouncement(ann: DianaAnnouncement): void;
  setReconnecting(reconnecting: boolean): void;
  setProviderLabel(label: string): void;
  reset(): void;
}

const INITIAL_STATE: Omit<DianaPodStoreState,
  | "setActive"
  | "setSeats"
  | "updateSeat"
  | "pushAnnouncement"
  | "setReconnecting"
  | "setProviderLabel"
  | "reset"> = {
  active: false,
  seats: [],
  announcements: [],
  reconnecting: false,
  providerLabel: "Deterministic",
};

const ANNOUNCEMENT_HISTORY = 8;

export const useDianaPodStore = create<DianaPodStoreState>((set) => ({
  ...INITIAL_STATE,
  setActive: (active) => set({ active }),
  setSeats: (seats) => set({ seats }),
  updateSeat: (seat) =>
    set((s) => ({
      seats: s.seats.map((existing) => (existing.seatId === seat.seatId ? { ...existing, ...seat } : existing)),
    })),
  pushAnnouncement: (ann) =>
    set((s) => ({
      announcements: [ann, ...s.announcements].slice(0, ANNOUNCEMENT_HISTORY),
    })),
  setReconnecting: (reconnecting) => set({ reconnecting }),
  setProviderLabel: (providerLabel) => set({ providerLabel }),
  reset: () => set(INITIAL_STATE),
}));

export function selectLatestAnnouncement(state: DianaPodStoreState): string | undefined {
  return state.announcements[0]?.actionLabel;
}
