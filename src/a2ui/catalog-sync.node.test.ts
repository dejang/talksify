import {
  mkdtempSync,
  readFileSync,
  rmSync,
  statSync,
  utimesSync,
  writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { Catalog } from "@a2ui/web_core/v1_0";
import { beforeEach, describe, expect, it } from "vitest";
import { talksifyCatalog } from "./catalog";
import { syncA2uiCatalog } from "../../vite.config";

function readGeneratedCatalog(catalogOutputPath: string) {
  const raw = readFileSync(catalogOutputPath, "utf8");
  const json: Record<string, unknown> = JSON.parse(raw);
  return Catalog.fromJson(json);
}

describe("syncA2uiCatalog", () => {
  let outputPath: string;

  beforeEach(() => {
    const directory = mkdtempSync(join(tmpdir(), "talksify-catalog-"));
    outputPath = join(directory, "a2ui_catalog.json");
    return () => rmSync(directory, { recursive: true, force: true });
  });

  it.each(["missing", "stale"])(
    "generates the catalog schema and component types when the file is %s",
    async (state) => {
      if (state === "stale") {
        writeFileSync(outputPath, '{"stale":true}\n');
      }

      await syncA2uiCatalog(outputPath);

      const catalog = readGeneratedCatalog(outputPath);
      expect(catalog.toJson()).toEqual(talksifyCatalog.toJson());
      expect([...catalog.components.keys()].sort()).toEqual(
        [...talksifyCatalog.components.keys()].sort(),
      );
    },
  );

  it("generates a Button schema that validates actions, variants and sizes", async () => {
    await syncA2uiCatalog(outputPath);

    const parsedButton = readGeneratedCatalog(outputPath).components.get("Button");
    const buttonCases = [
      {
        valid: true,
        payload: {
          label: "Confirm",
          action: { event: { name: "confirm" } },
          variant: "outline",
          size: "sm",
          disabled: false,
        },
      },
      {
        valid: false,
        payload: {
          label: "Missing action",
        },
      },
      {
        valid: false,
        payload: {
          label: "Invalid variant",
          action: { event: { name: "confirm" } },
          variant: "unsupported",
        },
      },
      {
        valid: false,
        payload: {
          label: "Invalid size",
          action: { event: { name: "confirm" } },
          size: "xxl",
        },
      },
    ];

    for (const { payload, valid } of buttonCases) {
      expect(parsedButton?.schema.safeParse(payload).success).toBe(valid);
    }
  });

  it("leaves the modification timestamp unchanged for an up-to-date catalog", async () => {
    await syncA2uiCatalog(outputPath);

    const pastTime = new Date("2000-01-01T00:00:00Z");
    utimesSync(outputPath, pastTime, pastTime);
    const mtimeBefore = statSync(outputPath).mtimeMs;

    await syncA2uiCatalog(outputPath);

    expect(statSync(outputPath).mtimeMs).toBe(mtimeBefore);
  });
});
