import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { MotionGlobalConfig } from "motion/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { DictationApp } from "./Dictation";
import { AppEvent, AppPayloadType } from "./events";

type EventCallback = (event: { payload: unknown }) => void;

const tauriMocks = vi.hoisted(() => {
  const listeners = new Map<string, Set<EventCallback>>();
  const listen = vi.fn((eventName: string, handler: EventCallback) => {
    let handlers = listeners.get(eventName);
    if (!handlers) {
      handlers = new Set();
      listeners.set(eventName, handlers);
    }
    handlers.add(handler);
    return Promise.resolve(() => {
      handlers.delete(handler);
    });
  });
  const show = vi.fn().mockResolvedValue(undefined);
  const hide = vi.fn().mockResolvedValue(undefined);
  const getCurrentWindow = vi.fn(() => ({ show, hide }));

  return { listeners, listen, show, hide, getCurrentWindow };
});

vi.mock("@tauri-apps/api/event", () => ({
  listen: tauriMocks.listen,
}));

vi.mock("@tauri-apps/api/window", () => ({
  getCurrentWindow: tauriMocks.getCurrentWindow,
}));

function emitEvent(eventName: string, payload: unknown) {
  const handlers = tauriMocks.listeners.get(eventName);
  if (!handlers || handlers.size === 0) {
    throw new Error(`No listener registered for ${eventName}`);
  }
  const event = { payload };
  for (const handler of handlers) {
    handler(event);
  }
}

describe("DictationApp", () => {
  let container: HTMLDivElement;
  let originalSkipAnimations: boolean | undefined;
  let root: Root;
  let originalMatchMedia: typeof window.matchMedia | undefined;

  beforeEach(() => {
    originalSkipAnimations = MotionGlobalConfig.skipAnimations;
    MotionGlobalConfig.skipAnimations = true;
    (globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
    tauriMocks.listeners.clear();
    tauriMocks.listen.mockClear();
    tauriMocks.show.mockClear();
    tauriMocks.hide.mockClear();
    tauriMocks.getCurrentWindow.mockClear();

    originalMatchMedia = window.matchMedia;
    Object.defineProperty(window, "matchMedia", {
      writable: true,
      configurable: true,
      value: vi.fn().mockImplementation((query: string) => ({
        matches: query === "(prefers-reduced-motion: reduce)",
        media: query,
        onchange: null,
        addEventListener: vi.fn(),
        removeEventListener: vi.fn(),
        addListener: vi.fn(),
        removeListener: vi.fn(),
        dispatchEvent: vi.fn(),
      })),
    });

    container = document.createElement("div");
    document.body.appendChild(container);
    root = createRoot(container);
  });

  afterEach(async () => {
    await act(async () => {
      root.unmount();
    });
    MotionGlobalConfig.skipAnimations = originalSkipAnimations;
    container.remove();
    Object.defineProperty(window, "matchMedia", {
      writable: true,
      configurable: true,
      value: originalMatchMedia,
    });
  });

  it("renders microphone meter on mount and updates aria-valuenow on audio-level events", async () => {
    await act(async () => {
      root.render(<DictationApp />);
    });

    const meter = container.querySelector('[role="meter"]');
    expect(meter).not.toBeNull();
    expect(meter?.getAttribute("aria-valuenow")).toBe("0");

    await act(async () => {
      emitEvent(AppEvent.AudioLevel, 0.75);
    });

    expect(container.querySelector('[role="meter"]')?.getAttribute("aria-valuenow")).toBe("0.75");
  });

  it("hides meter on transcribing, stays empty on plain dictation-stopped, and resets meter on dictation-started", async () => {
    await act(async () => {
      root.render(<DictationApp />);
    });

    await act(async () => {
      emitEvent(AppEvent.AudioLevel, 0.5);
    });
    expect(container.querySelector('[role="meter"]')?.getAttribute("aria-valuenow")).toBe("0.5");

    await act(async () => {
      emitEvent(AppEvent.App, { type: AppPayloadType.DictationTranscribing });
    });
    expect(container.querySelector('[role="meter"]')).toBeNull();

    await act(async () => {
      emitEvent(AppEvent.App, { type: AppPayloadType.DictationStopped });
    });
    expect(container.querySelector('[role="meter"]')).toBeNull();
    expect(container.querySelector('[role="status"]')).toBeNull();
    expect(container.textContent?.trim()).toBe("");

    await act(async () => {
      emitEvent(AppEvent.App, { type: AppPayloadType.DictationStarted });
    });
    const meter = container.querySelector('[role="meter"]');
    expect(meter).not.toBeNull();
    expect(meter?.getAttribute("aria-valuenow")).toBe("0");
  });

  it("renders assistant request text and status region when assistant-started arrives", async () => {
    await act(async () => {
      root.render(<DictationApp />);
    });

    await act(async () => {
      emitEvent(AppEvent.App, { type: AppPayloadType.AssistantStarted, data: "Check disk usage" });
    });

    expect(container.textContent).toContain("Check disk usage");
    expect(container.querySelector('[role="status"]')).not.toBeNull();
  });

  it("renders active tool during assistant processing and clears it on assistant-thinking", async () => {
    await act(async () => {
      root.render(<DictationApp />);
    });

    await act(async () => {
      emitEvent(AppEvent.App, { type: AppPayloadType.AssistantStarted, data: "Check disk usage" });
      emitEvent(AppEvent.Assistant, { type: "assistant-tool-call", data: "shell" });
    });

    expect(container.textContent).toContain("Check disk usage");
    expect(container.querySelector('[role="status"]')?.textContent).toContain("Running shell");

    await act(async () => {
      emitEvent(AppEvent.Assistant, { type: "assistant-thinking" });
    });

    expect(container.textContent).toContain("Check disk usage");
    expect(container.querySelector('[role="status"]')?.textContent?.trim()).toBe("");
  });

  it("shows meter when dictation interrupts assistant processing and restores processing text and tool on stop", async () => {
    await act(async () => {
      root.render(<DictationApp />);
    });

    await act(async () => {
      emitEvent(AppEvent.App, { type: AppPayloadType.AssistantStarted, data: "Check disk usage" });
    });

    await act(async () => {
      emitEvent(AppEvent.App, { type: AppPayloadType.DictationStarted });
      emitEvent(AppEvent.Assistant, { type: "assistant-tool-call", data: "search" });
    });

    expect(container.querySelector('[role="meter"]')).not.toBeNull();

    await act(async () => {
      emitEvent(AppEvent.App, { type: AppPayloadType.DictationTranscribing });
    });

    await act(async () => {
      emitEvent(AppEvent.App, { type: AppPayloadType.DictationStopped });
    });

    expect(container.textContent).toContain("Check disk usage");
    expect(container.querySelector('[role="status"]')?.textContent).toContain("Running search");
  });

  it("keeps the meter visible when the assistant expands during capture and hides the overlay on stop", async () => {
    await act(async () => {
      root.render(<DictationApp />);
    });

    await act(async () => {
      emitEvent(AppEvent.App, { type: AppPayloadType.AssistantStarted, data: "Check disk usage" });
      emitEvent(AppEvent.App, { type: AppPayloadType.DictationStarted });
    });

    await act(async () => {
      emitEvent(AppEvent.App, { type: AppPayloadType.AssistantWindowExpanded });
    });

    expect(container.querySelector('[role="meter"]')).not.toBeNull();
    expect(tauriMocks.hide).not.toHaveBeenCalled();

    await act(async () => {
      emitEvent(AppEvent.App, { type: AppPayloadType.DictationStopped });
    });

    expect(container.querySelector('[role="meter"]')).toBeNull();
    expect(container.querySelector('[role="status"]')).toBeNull();
    expect(container.textContent).not.toContain("Check disk usage");
    expect(tauriMocks.hide).toHaveBeenCalled();
  });

  it("clears processing text when assistant-closed arrives while processing", async () => {
    await act(async () => {
      root.render(<DictationApp />);
    });

    await act(async () => {
      emitEvent(AppEvent.App, { type: AppPayloadType.AssistantStarted, data: "Check disk usage" });
    });
    expect(container.textContent).toContain("Check disk usage");

    await act(async () => {
      emitEvent(AppEvent.App, { type: AppPayloadType.AssistantClosed });
    });
    expect(container.textContent).not.toContain("Check disk usage");
  });

  it("leaves visible state unchanged when malformed or unknown payloads arrive", async () => {
    await act(async () => {
      root.render(<DictationApp />);
    });

    await act(async () => {
      emitEvent(AppEvent.App, { type: AppPayloadType.AssistantStarted, data: "Check disk usage" });
      emitEvent(AppEvent.Assistant, { type: "assistant-tool-call", data: "shell" });
    });

    const invalidPayloads: unknown[] = [
      null,
      "invalid",
      123,
      {},
      { type: "unknown-event" },
      { type: AppPayloadType.AssistantStarted },
      { type: AppPayloadType.AssistantStarted, data: 42 },
      { type: "assistant-tool-call" },
      { type: "assistant-tool-call", data: 99 },
    ];

    await act(async () => {
      for (const payload of invalidPayloads) {
        emitEvent(AppEvent.App, payload);
        emitEvent(AppEvent.Assistant, payload);
      }
    });

    expect(container.textContent).toContain("Check disk usage");
    expect(container.querySelector('[role="status"]')?.textContent).toContain("Running shell");
  });
});
