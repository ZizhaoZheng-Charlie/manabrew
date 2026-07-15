import type { ReactNode } from "react";

/**
 * Small always-visible banner for Diana's four-seat Commander pod. Shows the
 * seat controllers, Diana's latest public announcement, and whether the
 * deterministic fallback is currently engaged for either Diana or the
 * enhanced-Forge seats. Never surfaces private reasoning.
 */

export interface DianaPodSeatStatus {
  seatId: string;
  seatName: string;
  controller: "human" | "remote-strategist" | "enhanced-forge";
  active: boolean;
  connected: boolean;
  fallbackEngaged: boolean;
}

export interface DianaPodBannerProps {
  seats: DianaPodSeatStatus[];
  latestAnnouncement?: string;
  providerLabel: string;
  reconnecting?: boolean;
  onOpenReconnect?: () => void;
}

export function DianaPodBanner(props: DianaPodBannerProps): ReactNode {
  const { seats, latestAnnouncement, providerLabel, reconnecting, onOpenReconnect } = props;
  const anyFallback = seats.some((s) => s.fallbackEngaged);

  return (
    <div
      role="status"
      aria-live="polite"
      className="flex flex-col gap-2 rounded-lg border border-purple-500/50 bg-purple-950/70 px-4 py-3 text-sm text-purple-50 shadow"
    >
      <div className="flex items-center justify-between gap-4">
        <div className="flex items-center gap-2 font-semibold">
          <span aria-hidden>◇</span>
          Diana&rsquo;s Pod
          <span className="rounded bg-purple-800/70 px-2 py-0.5 text-xs uppercase tracking-wide">
            {providerLabel}
          </span>
        </div>
        {reconnecting && (
          <button
            type="button"
            onClick={onOpenReconnect}
            className="rounded bg-amber-600 px-3 py-1 text-xs font-semibold text-black hover:bg-amber-500"
          >
            Reconnecting…
          </button>
        )}
      </div>

      <ul className="flex flex-wrap gap-2 text-xs">
        {seats.map((seat) => (
          <li
            key={seat.seatId}
            className={
              "flex items-center gap-2 rounded border border-purple-400/30 bg-purple-900/60 px-2 py-1 " +
              (seat.active ? "ring-2 ring-yellow-300" : "") +
              (!seat.connected ? " opacity-60" : "")
            }
          >
            <span className="font-semibold">{seat.seatName}</span>
            <span className="uppercase tracking-wide">{labelFor(seat.controller)}</span>
            {seat.fallbackEngaged && (
              <span className="rounded bg-amber-500/90 px-1 py-0.5 text-[10px] font-semibold text-black">
                fallback
              </span>
            )}
          </li>
        ))}
      </ul>

      {latestAnnouncement && (
        <p className="italic text-purple-100">
          <span aria-hidden>“</span>
          {latestAnnouncement}
          <span aria-hidden>”</span>
        </p>
      )}

      {anyFallback && !latestAnnouncement && (
        <p className="text-xs text-amber-200">
          Deterministic fallback active — the game continues on native Forge decisions.
        </p>
      )}
    </div>
  );
}

function labelFor(controller: DianaPodSeatStatus["controller"]): string {
  switch (controller) {
    case "human":
      return "You";
    case "remote-strategist":
      return "Diana";
    case "enhanced-forge":
      return "Forge+";
    default:
      return controller;
  }
}
