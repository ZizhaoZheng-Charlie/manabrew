import { describe, expect, test } from "vitest";

import {
  analyseRoles,
  buildStrategyProfile,
  freezeStrategyProfile,
  isLegalForCommander,
  validateDeck,
  type CommanderStrategyProfileDto,
  type DeckBrief,
} from "@/game/dianaDeckLab";

function fakeCard(
  name: string,
  overrides: Partial<import("@/types/scryfall").ScryfallCard> = {},
): import("@/types/scryfall").ScryfallCard {
  return {
    id: name,
    name,
    oracle_text: "",
    type_line: "Creature",
    color_identity: ["R"],
    legalities: { commander: "legal" } as any,
    ...overrides,
  } as any;
}

describe("dianaDeckLab.analyseRoles", () => {
  test("tags counterspells", () => {
    const roles = analyseRoles(
      fakeCard("Counterspell", { oracle_text: "Counter target spell.", type_line: "Instant" }),
    );
    expect(roles).toContain("counter");
  });
  test("tags board wipes", () => {
    const roles = analyseRoles(
      fakeCard("Wrath of God", {
        oracle_text: "Destroy all creatures. They can't be regenerated.",
        type_line: "Sorcery",
      }),
    );
    expect(roles).toContain("wipe");
  });
  test("tags ramp", () => {
    const roles = analyseRoles(
      fakeCard("Sol Ring", {
        oracle_text: "{T}: Add {C}{C}.",
        type_line: "Artifact",
      }),
    );
    expect(roles).toContain("ramp");
  });
  test("defaults creatures to threat", () => {
    const roles = analyseRoles(
      fakeCard("Random Beater", { oracle_text: "Bash.", type_line: "Creature — Ogre" }),
    );
    expect(roles).toContain("threat");
  });
});

describe("dianaDeckLab.isLegalForCommander", () => {
  test("rejects banned cards", () => {
    const res = isLegalForCommander(
      fakeCard("Golos", { legalities: { commander: "banned" } as any }),
      ["R"],
    );
    expect(res.legal).toBe(false);
  });
  test("rejects off-identity cards", () => {
    const res = isLegalForCommander(
      fakeCard("Snapcaster Mage", { color_identity: ["U"] }),
      ["R"],
    );
    expect(res.legal).toBe(false);
  });
});

describe("dianaDeckLab validation", () => {
  const brief: DeckBrief = {
    commanderCard: fakeCard("Krenko, Mob Boss"),
    archetype: "aggro",
    bracket: 2,
  };
  const mainboard = [
    fakeCard("Sol Ring", { oracle_text: "{T}: Add {C}{C}.", type_line: "Artifact" }),
    fakeCard("Mountain", { type_line: "Basic Land — Mountain" }),
  ];

  test("rejects decks with the wrong card count", () => {
    const profile = buildStrategyProfile(brief, mainboard);
    const warnings = validateDeck({
      deckName: profile.deckName,
      commanderName: profile.commanderName,
      mainboard: [mainboard[0]!.name],
      strategyProfile: profile,
    });
    expect(warnings.some((w) => w.code === "legality")).toBe(true);
  });

  test("freezeStrategyProfile locks the roles map", () => {
    const profile: CommanderStrategyProfileDto = buildStrategyProfile(brief, mainboard);
    const frozen = freezeStrategyProfile(profile);
    expect(() => {
      (frozen.roles as any)["hacked"] = ["engine"];
    }).toThrow();
  });
});
