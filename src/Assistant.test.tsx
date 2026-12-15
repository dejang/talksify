import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { talksifyCatalogId } from "@/a2ui/catalog";
import { AssistantApp, AssistantPayloadType } from "./Assistant";
import { AppEvent, AppPayloadType } from "./events";

type EventCallback = (event: { payload: unknown }) => void;

const tauriEventMocks = vi.hoisted(() => {
  const listeners = new Map<string, Set<EventCallback>>();
  const emitTo = vi.fn().mockResolvedValue(undefined);
  const listen = vi.fn((eventName: string, handler: EventCallback) => {
    let handlers = listeners.get(eventName);
    if (!handlers) {
      handlers = new Set();
      listeners.set(eventName, handlers);
    }
    handlers.add(handler);
    return Promise.resolve(() => {
      listeners.get(eventName)?.delete(handler);
    });
  });

  const isVisible = vi.fn().mockResolvedValue(true);
  const getCurrentWindow = vi.fn(() => ({ isVisible }));
  const assistantProvider = vi.fn<() => Promise<string>>();
  const openUrl = vi.fn();
  return { listeners, emitTo, listen, isVisible, getCurrentWindow, assistantProvider, openUrl };
});

vi.mock("@tauri-apps/api/core", () => ({
  async invoke(command: string) {
    if (command === "assistant_provider") return tauriEventMocks.assistantProvider();
    throw new Error(`Unexpected command: ${command}`);
  },
}));

vi.mock("@tauri-apps/plugin-opener", () => ({ openUrl: tauriEventMocks.openUrl }));

vi.mock("@tauri-apps/api/event", () => ({
  emitTo: tauriEventMocks.emitTo,
  listen: tauriEventMocks.listen,
}));

vi.mock("@tauri-apps/api/window", () => ({
  getCurrentWindow: tauriEventMocks.getCurrentWindow,
}));

function emitAssistantEvent(payload: unknown) {
  const handlers = tauriEventMocks.listeners.get("assistant-event");
  if (!handlers || handlers.size === 0) {
    throw new Error("No listener registered for assistant-event");
  }
  const event = { payload };
  for (const handler of handlers) {
    handler(event);
  }
}

function emitAppEvent(payload: unknown) {
  const handlers = tauriEventMocks.listeners.get(AppEvent.App);
  if (!handlers || handlers.size === 0) {
    throw new Error(`No listener registered for ${AppEvent.App}`);
  }
  const event = { payload };
  for (const handler of handlers) {
    handler(event);
  }
}

function emitAssistantMessage(envelope: Record<string, unknown>) {
  emitAssistantEvent({
    type: "assistant-message",
    data: envelope,
  });
}

function findButtonByText(container: HTMLElement, label: string): HTMLButtonElement {
  const buttons = Array.from(container.querySelectorAll("button"));
  const match = buttons.find((button) => button.textContent?.trim() === label);
  if (!match) {
    throw new Error(`Expected button with label "${label}"`);
  }
  return match;
}

describe("AssistantApp", () => {
  let container: HTMLDivElement;
  let root: Root;
  let originalMatchMedia: typeof window.matchMedia | undefined;

  beforeEach(() => {
    (globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
    tauriEventMocks.listeners.clear();
    tauriEventMocks.emitTo.mockClear();
    tauriEventMocks.listen.mockClear();
    tauriEventMocks.isVisible.mockReset().mockResolvedValue(true);
    tauriEventMocks.getCurrentWindow.mockClear();
    tauriEventMocks.assistantProvider.mockReset().mockResolvedValue("local");
    tauriEventMocks.openUrl.mockReset().mockResolvedValue(undefined);

    originalMatchMedia = window.matchMedia;
    Object.defineProperty(window, "matchMedia", {
      writable: true,
      configurable: true,
      value: vi.fn().mockImplementation((query: string) => ({
        matches: false,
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
    container.remove();
    Object.defineProperty(window, "matchMedia", {
      writable: true,
      configurable: true,
      value: originalMatchMedia,
    });
  });

  it("emits a resolved A2UI v1.0 action envelope when clicking a surface button", async () => {
    await act(async () => {
      root.render(<AssistantApp />);
    });

    await act(async () => {
      emitAssistantMessage({
        version: "1.0",
        createSurface: {
          surfaceId: "order_surface",
          catalogId: talksifyCatalogId,
          dataModel: {
            order: {
              id: "ORD-42",
              title: "Priority Shipment",
            },
            summary: "Approve Priority Shipment",
          },
          components: [
            {
              id: "root",
              component: "Column",
              children: ["heading", "approve_btn", "dismiss_btn"],
            },
            {
              id: "heading",
              component: "Text",
              text: { "@path": "/order/title" },
            },
            {
              id: "approve_btn",
              component: "Button",
              label: "Approve",
              action: {
                event: {
                  name: "approve_order",
                  userMessage: { "@path": "/summary" },
                  context: {
                    orderId: { "@path": "/order/id" },
                    title: { "@path": "/order/title" },
                    urgent: true,
                  },
                },
              },
            },
            {
              id: "dismiss_btn",
              component: "Button",
              label: "Dismiss",
              action: {
                event: {
                  name: "dismiss_order",
                  context: {
                    orderId: { "@path": "/order/id" },
                  },
                },
              },
            },
          ],
        },
      });
    });

    tauriEventMocks.emitTo.mockClear();
    const approveButton = findButtonByText(container, "Approve");
    await act(async () => {
      approveButton.click();
    });

    expect(tauriEventMocks.emitTo).toHaveBeenCalledTimes(1);
    const [target, eventName, envelope] = tauriEventMocks.emitTo.mock.calls[0] as [
      unknown,
      string,
      {
        version: string;
        action: {
          name: string;
          surfaceId: string;
          sourceComponentId: string;
          context: Record<string, unknown>;
          timestamp: string;
          userMessage?: string;
        };
      },
    ];

    expect(target).toEqual({ kind: "App" });
    expect(eventName).toBe("assistant-action");
    expect(envelope.version).toBe("1.0");
    expect(envelope.action.name).toBe("approve_order");
    expect(envelope.action.surfaceId).toBe("order_surface");
    expect(envelope.action.sourceComponentId).toBe("approve_btn");
    expect(envelope.action.context).toEqual({
      orderId: "ORD-42",
      title: "Priority Shipment",
      urgent: true,
    });
    expect(envelope.action.userMessage).toBe("Approve Priority Shipment");
    expect(Number.isNaN(Date.parse(envelope.action.timestamp))).toBe(false);

    tauriEventMocks.emitTo.mockClear();

    const dismissButton = findButtonByText(container, "Dismiss");
    await act(async () => {
      dismissButton.click();
    });

    expect(tauriEventMocks.emitTo).toHaveBeenCalledTimes(1);
    const [dismissTarget, dismissEvent, dismissEnvelope] = tauriEventMocks.emitTo.mock.calls[0] as [
      unknown,
      string,
      {
        version: string;
        action: Record<string, unknown>;
      },
    ];

    expect(dismissTarget).toEqual({ kind: "App" });
    expect(dismissEvent).toBe("assistant-action");
    expect(dismissEnvelope.version).toBe("1.0");
    expect(dismissEnvelope.action.name).toBe("dismiss_order");
    expect(dismissEnvelope.action.surfaceId).toBe("order_surface");
    expect(dismissEnvelope.action.sourceComponentId).toBe("dismiss_btn");
    expect(dismissEnvelope.action.context).toEqual({ orderId: "ORD-42" });
    expect("userMessage" in dismissEnvelope.action).toBe(false);
    expect(Number.isNaN(Date.parse(String(dismissEnvelope.action.timestamp)))).toBe(false);
  });

  it("updates rendered UI when updateDataModel and updateComponents arrive for an existing surface", async () => {
    await act(async () => {
      root.render(<AssistantApp />);
    });

    await act(async () => {
      emitAssistantMessage({
        version: "1.0",
        createSurface: {
          surfaceId: "status_surface",
          catalogId: talksifyCatalogId,
          dataModel: {
            status: "Pending review",
          },
          components: [
            {
              id: "root",
              component: "Column",
              children: ["status_text", "action_btn"],
            },
            {
              id: "status_text",
              component: "Text",
              text: { "@path": "/status" },
            },
            {
              id: "action_btn",
              component: "Button",
              label: "Refresh",
              action: {
                event: {
                  name: "refresh",
                },
              },
            },
          ],
        },
      });
    });

    expect(container.textContent).toContain("Pending review");
    expect(findButtonByText(container, "Refresh")).toBeTruthy();

    await act(async () => {
      emitAssistantMessage({
        version: "1.0",
        updateDataModel: {
          surfaceId: "status_surface",
          path: "/status",
          value: "Approved",
        },
      });
    });

    expect(container.textContent).toContain("Approved");
    expect(container.textContent).not.toContain("Pending review");

    await act(async () => {
      emitAssistantMessage({
        version: "1.0",
        updateComponents: {
          surfaceId: "status_surface",
          components: [
            {
              id: "status_text",
              component: "Text",
              text: "Completed",
            },
            {
              id: "action_btn",
              component: "Button",
              label: "Done",
              action: {
                event: {
                  name: "close",
                },
              },
            },
          ],
        },
      });
    });

    expect(container.textContent).toContain("Completed");
    expect(container.textContent).not.toContain("Approved");
    expect(findButtonByText(container, "Done")).toBeTruthy();
  });

  it("shows a plan limit and lets the user retry opening usage settings without exposing opener errors", async () => {
    tauriEventMocks.assistantProvider.mockResolvedValueOnce("openai");
    tauriEventMocks.openUrl.mockRejectedValueOnce(new Error("private opener details"));
    await act(async () => {
      root.render(<AssistantApp />);
    });
    expect(container.textContent).toContain("Using ChatGPT plan");

    await act(async () => {
      emitAssistantEvent({
        type: AssistantPayloadType.Outcome,
        data: {
          status: "failed",
          accepted: 0,
          rejected: 0,
          failures: ["ChatGPT plan usage limit reached. Select Manage usage to check your limits."],
        },
      });
    });
    expect(container.querySelector('[role="status"]')?.textContent).toContain("ChatGPT plan usage limit reached");
    await act(async () => {
      findButtonByText(container, "Manage usage").click();
    });
    expect(container.querySelector('[role="alert"]')?.textContent).toContain("chatgpt.com/settings/usage");
    expect(container.textContent).not.toContain("private opener details");

    await act(async () => {
      findButtonByText(container, "Manage usage").click();
    });
    expect(tauriEventMocks.openUrl).toHaveBeenNthCalledWith(2, "https://chatgpt.com/settings/usage");
    expect(container.querySelector('[role="alert"]')).toBeNull();
  });

  it("displays Ready on mount and updates status across thinking, tool call, and message events", async () => {
    await act(async () => {
      root.render(<AssistantApp />);
    });

    const statusRegion = container.querySelector('[role="status"]');
    const mainRegion = container.querySelector("main");
    expect(statusRegion?.textContent).toBe("Ready");
    expect(mainRegion?.children.length).toBe(0);
    expect(container.textContent).not.toMatch(/Using ChatGPT plan|Manage usage/);

    await act(async () => {
      emitAssistantEvent({ type: AssistantPayloadType.Thinking });
    });

    expect(statusRegion?.textContent).toBe("Thinking...");
    expect(mainRegion?.children.length).toBe(0);

    await act(async () => {
      emitAssistantEvent({ type: AssistantPayloadType.ToolCall, data: "search" });
    });

    expect(statusRegion?.textContent).toContain("search");
    expect(mainRegion?.children.length).toBe(0);

    await act(async () => {
      emitAssistantMessage({
        version: "1.0",
        createSurface: {
          surfaceId: "summary_surface",
          catalogId: talksifyCatalogId,
          components: [
            {
              id: "root",
              component: "Column",
              children: ["summary_text"],
            },
            {
              id: "summary_text",
              component: "Text",
              text: "Initial summary",
            },
          ],
        },
      });
    });

    expect(mainRegion?.textContent).toContain("Initial summary");
    expect(statusRegion?.textContent).toContain("search");

    await act(async () => {
      emitAssistantEvent({ type: AssistantPayloadType.Thinking });
    });

    expect(statusRegion?.textContent).toBe("Thinking...");
    expect(mainRegion?.textContent).toContain("Initial summary");

    await act(async () => {
      emitAssistantEvent({ type: AssistantPayloadType.ToolCall, data: "search" });
    });

    expect(statusRegion?.textContent).toContain("search");
    expect(mainRegion?.textContent).toContain("Initial summary");

    await act(async () => {
      emitAssistantEvent({ type: AssistantPayloadType.Thinking });
    });

    expect(statusRegion?.textContent).toBe("Thinking...");

    await act(async () => {
      emitAssistantMessage({
        version: "1.0",
        updateComponents: {
          surfaceId: "summary_surface",
          components: [
            {
              id: "summary_text",
              component: "Text",
              text: "Updated summary",
            },
          ],
        },
      });
    });

    expect(mainRegion?.textContent).toContain("Updated summary");
    expect(statusRegion?.textContent).toBe("Thinking...");
  });

  it("returns status to Ready when idle arrives after thinking or tool call", async () => {
    await act(async () => {
      root.render(<AssistantApp />);
    });

    const statusRegion = container.querySelector('[role="status"]');

    await act(async () => {
      emitAssistantEvent({ type: AssistantPayloadType.Thinking });
    });
    expect(statusRegion?.textContent).toBe("Thinking...");

    await act(async () => {
      emitAssistantEvent({ type: AssistantPayloadType.Idle });
    });
    expect(statusRegion?.textContent).toBe("Ready");

    await act(async () => {
      emitAssistantEvent({ type: AssistantPayloadType.ToolCall, data: "search" });
    });
    expect(statusRegion?.textContent).toContain("search");

    await act(async () => {
      emitAssistantEvent({ type: AssistantPayloadType.Idle });
    });
    expect(statusRegion?.textContent).toBe("Ready");
  });

  it("displays outcome summary when Outcome event arrives with empty failures", async () => {
    await act(async () => {
      root.render(<AssistantApp />);
    });

    const statusRegion = container.querySelector('[role="status"]');

    await act(async () => {
      emitAssistantEvent({ type: AssistantPayloadType.Thinking });
    });
    expect(statusRegion?.textContent).toBe("Thinking...");

    await act(async () => {
      emitAssistantEvent({
        type: AssistantPayloadType.Outcome,
        data: {
          status: "completed",
          accepted: 2,
          rejected: 0,
          failures: [],
        },
      });
    });

    expect(statusRegion?.textContent).toBe("completed · 2 accepted · 0 rejected");
  });

  it("displays outcome summary with failures when Outcome event has multiple failures", async () => {
    await act(async () => {
      root.render(<AssistantApp />);
    });

    const statusRegion = container.querySelector('[role="status"]');

    await act(async () => {
      emitAssistantEvent({ type: AssistantPayloadType.ToolCall, data: "search" });
    });
    expect(statusRegion?.textContent).toContain("search");

    await act(async () => {
      emitAssistantEvent({
        type: AssistantPayloadType.Outcome,
        data: {
          status: "partial",
          accepted: 1,
          rejected: 2,
          failures: ["missing surface", "invalid props"],
        },
      });
    });

    expect(statusRegion?.textContent).toBe("partial · 1 accepted · 2 rejected: missing surface; invalid props");
  });

  it("transitions status away from outcome when Thinking or Idle arrives after Outcome", async () => {
    await act(async () => {
      root.render(<AssistantApp />);
    });

    const statusRegion = container.querySelector('[role="status"]');

    await act(async () => {
      emitAssistantEvent({
        type: AssistantPayloadType.Outcome,
        data: {
          status: "completed",
          accepted: 1,
          rejected: 0,
          failures: [],
        },
      });
    });
    expect(statusRegion?.textContent).toBe("completed · 1 accepted · 0 rejected");

    await act(async () => {
      emitAssistantEvent({ type: AssistantPayloadType.Thinking });
    });
    expect(statusRegion?.textContent).toBe("Thinking...");

    await act(async () => {
      emitAssistantEvent({
        type: AssistantPayloadType.Outcome,
        data: {
          status: "partial",
          accepted: 1,
          rejected: 1,
          failures: ["one failure"],
        },
      });
    });
    expect(statusRegion?.textContent).toBe("partial · 1 accepted · 1 rejected: one failure");

    await act(async () => {
      emitAssistantEvent({ type: AssistantPayloadType.Idle });
    });
    expect(statusRegion?.textContent).toBe("Ready");
  });

  it("ignores unknown and malformed payloads without changing status or rendered UI", async () => {
    await act(async () => {
      root.render(<AssistantApp />);
    });

    await act(async () => {
      emitAssistantMessage({
        version: "1.0",
        createSurface: {
          surfaceId: "stable_surface",
          catalogId: talksifyCatalogId,
          components: [
            {
              id: "root",
              component: "Column",
              children: ["stable_text"],
            },
            {
              id: "stable_text",
              component: "Text",
              text: "Stable content",
            },
          ],
        },
      });
      emitAssistantEvent({ type: AssistantPayloadType.ToolCall, data: "search" });
    });

    const statusRegion = container.querySelector('[role="status"]');
    const mainRegion = container.querySelector("main");
    expect(statusRegion?.textContent).toContain("search");
    expect(mainRegion?.textContent).toContain("Stable content");

    const invalidPayloads: unknown[] = [
      null,
      "not-an-object",
      { type: "unknown-event" },
      { type: "Assistant", data: "[]" },
      { type: AssistantPayloadType.ToolCall },
      { type: AssistantPayloadType.Message, data: 123 },
      {
        type: AssistantPayloadType.Message,
        data: JSON.stringify({
          version: "1.0",
          updateComponents: {
            surfaceId: "stable_surface",
            components: [{ id: "stable_text", component: "Text", text: "Replaced content" }],
          },
        }),
      },
      { type: AssistantPayloadType.Outcome },
      { type: AssistantPayloadType.Outcome, data: { status: "unknown", accepted: 1, rejected: 0, failures: [] } },
      { type: AssistantPayloadType.Outcome, data: { status: "completed", accepted: "two", rejected: 0, failures: [] } },
      { type: AssistantPayloadType.Outcome, data: { status: "completed", accepted: 1, rejected: 0, failures: [123] } },
    ];

    await act(async () => {
      for (const payload of invalidPayloads) {
        emitAssistantEvent(payload);
      }
    });

    expect(statusRegion?.textContent).toContain("search");
    expect(mainRegion?.textContent).toContain("Stable content");
    expect(mainRegion?.textContent).not.toContain("Replaced content");
  });

  it("keeps content aria-hidden while window starts hidden and reveals on assistant-window-expanded", async () => {
    tauriEventMocks.isVisible.mockResolvedValueOnce(false);

    await act(async () => {
      root.render(<AssistantApp />);
    });

    await act(async () => {
      emitAssistantMessage({
        version: "1.0",
        createSurface: {
          surfaceId: "hidden_surface",
          catalogId: talksifyCatalogId,
          components: [
            {
              id: "root",
              component: "Column",
              children: ["hidden_text"],
            },
            {
              id: "hidden_text",
              component: "Text",
              text: "Hidden surface content",
            },
          ],
        },
      });
    });

    const wrapper = container.firstElementChild;
    expect(wrapper?.getAttribute("aria-hidden")).toBe("true");
    expect(container.querySelector("main")?.textContent).toContain("Hidden surface content");

    await act(async () => {
      emitAppEvent({ type: AppPayloadType.AssistantWindowExpanded });
    });

    expect(wrapper?.getAttribute("aria-hidden")).toBe("false");
    expect(container.querySelector("main")?.textContent).toContain("Hidden surface content");
  });
});
