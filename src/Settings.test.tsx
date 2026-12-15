import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { SettingsApp } from "./Settings";

const initial = {
  provider: "local",
  openai_model: null,
  base_url: "http://localhost:9000/v1",
  model: "local-small",
  thinking_level: "medium",
  parallelism: 3,
  max_repair_attempts: 2,
};

const noAccounts = { accounts: [], active: null, welcome: false, warning: null };
const personal = { id: "personal", email: "me@example.org", signed_in: true, plan_enabled: true };
const work = { id: "work", email: "work@example.org", signed_in: true, plan_enabled: false };
const saved = { ...noAccounts, accounts: [personal, work], active: personal.id };
const catalog = {
  account_id: personal.id,
  email: personal.email,
  models: [
    { slug: "chat-fast", display_name: "Fast chat" },
    { slug: "chat-pro", display_name: "Pro chat" },
  ],
};

type CommandArgs = {
  id?: string | null;
  connection?: { provider: string; base_url?: string };
};

const tauri = vi.hoisted(() => ({
  save: vi.fn(),
  close: vi.fn().mockResolvedValue(undefined),
  responses: {} as Record<string, (args: CommandArgs) => unknown>,
}));

vi.mock("@tauri-apps/api/core", () => ({
  async invoke(command: string, args: CommandArgs = {}) {
    if (command === "load_assistant_settings") return initial;
    if (command === "save_assistant_settings") return tauri.save(args);
    if (command in tauri.responses) return tauri.responses[command](args);
    throw new Error(`Unexpected command: ${command}`);
  },
}));

vi.mock("@tauri-apps/plugin-opener", () => ({ openUrl: vi.fn() }));

vi.mock("@tauri-apps/api/window", () => ({
  getCurrentWindow: () => ({ close: tauri.close }),
}));

function button(label: string, scope: ParentNode = document) {
  const match = Array.from(scope.querySelectorAll("button")).find((element) => {
    const value = element.querySelector('[data-slot="select-value"]') ?? element;
    return value.textContent?.trim() === label;
  });
  if (!match) throw new Error(`Expected button labeled "${label}"`);
  return match;
}

async function click(label: string, scope?: ParentNode) {
  await act(async () => {
    button(label, scope).click();
  });
}

async function chooseOption(label: string | RegExp) {
  const option = Array.from(document.querySelectorAll<HTMLElement>('[role="option"], [role="menuitemradio"]'))
    .find((element) => {
      const text = element.textContent?.trim() ?? "";
      return typeof label === "string" ? text === label : label.test(text);
    });
  if (!option) throw new Error(`Expected option "${label}"`);
  await act(async () => {
    option.click();
  });
}

function dialog() {
  const popup = document.querySelector('[role="dialog"]');
  if (!popup) throw new Error("Expected the ChatGPT account dialog");
  return popup;
}

function account(email: string) {
  const row = Array.from(dialog().querySelectorAll("li"))
    .find((item) => item.textContent?.includes(email));
  if (!row) throw new Error(`Expected saved account "${email}"`);
  return row;
}

function expectActiveAccount(email: string, permission: string) {
  const text = account(email).textContent;
  expect(text).toContain("Active");
  expect(text).toContain(permission);
}

describe("SettingsApp", () => {
  let container: HTMLDivElement;
  let root: Root;

  beforeEach(async () => {
    vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
    tauri.save.mockReset().mockResolvedValue(undefined);
    tauri.close.mockClear();
    tauri.responses = { chatgpt_accounts: () => saved, provider_models: () => catalog };
    container = document.createElement("div");
    document.body.appendChild(container);
    root = createRoot(container);
    await act(async () => {
      root.render(<SettingsApp />);
    });
  });

  afterEach(async () => {
    await act(async () => {
      root.unmount();
    });
    container.remove();
    vi.unstubAllGlobals();
  });

  function fieldLabel(label: string) {
    const match = Array.from(container.querySelectorAll("label"))
      .find((element) => element.textContent?.trim() === label);
    if (!match) throw new Error(`Expected label "${label}"`);
    return match;
  }

  async function chooseProvider(name: "Local" | "OpenAI") {
    await act(async () => {
      fieldLabel(name).click();
    });
  }

  function input(label: string) {
    const control = fieldLabel(label).control;
    if (!(control instanceof HTMLInputElement)) throw new Error(`Expected input labeled "${label}"`);
    return control;
  }

  async function edit(label: string, value: string) {
    const control = input(label);
    await act(async () => {
      Reflect.set(HTMLInputElement.prototype, "value", value, control);
      control.dispatchEvent(new Event("input", { bubbles: true }));
    });
  }

  it("saves the model ID from the edited local endpoint without changing the OpenAI choice", async () => {
    const endpoint = "http://localhost:8000/v1";
    tauri.responses.provider_models = ({ connection }) => {
      if (connection?.provider === "openai") return catalog;
      return {
        account_id: null,
        email: null,
        models: connection?.provider === "local" && connection.base_url === endpoint
          ? [{ slug: "local-large", display_name: "Large local model" }]
          : [{ slug: initial.model, display_name: "Small local model" }],
      };
    };
    await chooseProvider("OpenAI");
    await click("Choose a model");
    await chooseOption("Pro chat");
    await chooseProvider("Local");
    await edit("OpenAI-compatible endpoint", `  ${endpoint}  `);
    await click("Browse models");
    await chooseOption(/^Large local model/);
    await click("Save");

    expect(tauri.save).toHaveBeenCalledWith({
      settings: { ...initial, base_url: endpoint, model: "local-large", openai_model: "chat-pro" },
    });
  });

  it.each([
    ["fails", () => Promise.reject("Endpoint unavailable."), "Endpoint unavailable."],
    ["returns no models", () => ({ account_id: null, email: null, models: [] }), "This endpoint lists no models."],
  ] as const)("allows a manual model ID when local discovery %s", async (_, response, message) => {
    tauri.responses.provider_models = response;
    await click("Browse models");
    expect(document.querySelector('[role="menu"] [role="status"]')?.textContent).toContain(message);
    await click("Browse models");
    await edit("Model ID", "manual-model");
    await click("Save");

    expect(tauri.save).toHaveBeenCalledWith({
      settings: { ...initial, model: "manual-model" },
    });
  });

  it("explains plan use and requires an offered model before saving OpenAI with local edits", async () => {
    await edit("OpenAI-compatible endpoint", "http://localhost:8000/v1");
    await edit("Model ID", "draft-model");
    await chooseProvider("OpenAI");

    expect(container.textContent).toContain(`Active: ${personal.email}`);
    expect(container.textContent).toMatch(/prompts, conversation history and tool output.*page contents, to OpenAI/i);
    expect(container.textContent).toMatch(/use your ChatGPT plan or credits/i);
    expect(button("Save").disabled).toBe(true);
    await click("Choose a model");
    const labels = Array.from(document.querySelectorAll('[role="option"]'), option => option.textContent?.trim());
    expect(labels).toEqual(expect.arrayContaining(["Fast chat", "Pro chat"]));
    await chooseOption("Pro chat");
    await click("Save");

    expect(tauri.save).toHaveBeenCalledWith({
      settings: {
        ...initial,
        provider: "openai",
        openai_model: "chat-pro",
        base_url: "http://localhost:8000/v1",
        model: "draft-model",
      },
    });
  });

  it("requires a currently offered OpenAI model even when discovery returns no account details", async () => {
    const anonymousCatalog = { ...catalog, account_id: null, email: null };
    tauri.responses.chatgpt_accounts = () => noAccounts;
    tauri.responses.provider_models = () => anonymousCatalog;
    await chooseProvider("OpenAI");
    await click("Choose a model");
    await chooseOption("Pro chat");

    await chooseProvider("Local");
    tauri.responses.provider_models = () => ({
      ...anonymousCatalog,
      models: catalog.models.filter(model => model.slug !== "chat-pro"),
    });
    await chooseProvider("OpenAI");
    expect(container.querySelector('[role="alert"]')?.textContent).toMatch(/chat-pro is unavailable/i);
    expect(button("Save").disabled).toBe(true);

    await click("Choose a model");
    await chooseOption("Fast chat");
    await click("Save");
    expect(tauri.save).toHaveBeenCalledWith({
      settings: { ...initial, provider: "openai", openai_model: "chat-fast" },
    });
  });

  it("keeps both providers’ drafts across switches and saves the chosen OpenAI model with Local", async () => {
    await edit("Model ID", "draft-model");
    await chooseProvider("OpenAI");
    await click("Choose a model");
    await chooseOption("Fast chat");
    await chooseProvider("Local");
    expect(input("Model ID").value).toBe("draft-model");
    await chooseProvider("OpenAI");
    expect(button("Fast chat").getAttribute("role")).toBe("combobox");
    await chooseProvider("Local");
    await click("Save");

    expect(tauri.save).toHaveBeenCalledWith({
      settings: { ...initial, model: "draft-model", openai_model: "chat-fast" },
    });
  });

  it("blocks a previous account’s model while loading and until a replacement is selected", async () => {
    let current = { ...saved, accounts: [personal, { ...work, plan_enabled: true }] };
    const workCatalog = Promise.withResolvers<typeof catalog>();
    tauri.responses.chatgpt_accounts = () => current;
    tauri.responses.chatgpt_select_account = ({ id }) => {
      const selected = current.accounts.find(entry => entry.id === id);
      if (!selected) throw new Error(`Unknown account: ${id}`);
      current = { ...current, active: selected.id };
      return current;
    };
    tauri.responses.provider_models = ({ connection }) => {
      if (connection?.provider !== "openai") throw new Error("Expected OpenAI model discovery");
      return current.active === work.id ? workCatalog.promise : catalog;
    };
    await chooseProvider("OpenAI");
    await click("Choose a model");
    await chooseOption("Pro chat");
    expect(button("Save").disabled).toBe(false);

    await click("ChatGPT account");
    await click("Make active", account(work.email));
    await click("Close");
    expect(button("Save").disabled).toBe(true);
    await act(async () => {
      workCatalog.resolve({
        account_id: work.id,
        email: work.email,
        models: [{ slug: "work-chat", display_name: "Work chat" }],
      });
    });

    expect(container.textContent).toContain(`Active: ${work.email}`);
    expect(container.querySelector('[role="alert"]')?.textContent).toMatch(/chat-pro is unavailable/i);
    expect(button("Save").disabled).toBe(true);
    await click("Choose a model");
    await chooseOption("Work chat");
    await click("Save");
    expect(tauri.save).toHaveBeenCalledWith({
      settings: { ...initial, provider: "openai", openai_model: "work-chat" },
    });
  });

  it.each([
    ["signed out", noAccounts, "Sign in to ChatGPT in Settings."],
    ["model discovery fails", saved, "OpenAI is temporarily unavailable. Try again later."],
  ] as const)("can return to Local and save when %s", async (_, accounts, message) => {
    tauri.responses.chatgpt_accounts = () => accounts;
    tauri.responses.provider_models = () => Promise.reject(message);
    await chooseProvider("OpenAI");
    expect(container.querySelector('[role="alert"]')?.textContent).toContain(message);
    expect(button("Save").disabled).toBe(true);

    await chooseProvider("Local");
    expect(container.querySelector('[role="alert"]')).toBeNull();
    await click("Save");
    expect(tauri.save).toHaveBeenCalledWith({ settings: initial });
  });

  it("can cancel browser sign-in, retry and acknowledge the first connection without losing local edits", async () => {
    const browser = Promise.withResolvers<typeof noAccounts>();
    tauri.responses.chatgpt_accounts = () => noAccounts;
    tauri.responses.chatgpt_sign_in = () => browser.promise;
    tauri.responses.chatgpt_cancel_sign_in = () => browser.resolve(noAccounts);
    await edit("OpenAI-compatible endpoint", "http://localhost:8000/v1");
    await edit("Model ID", "draft-model");
    await click("ChatGPT account");
    await click("Continue with ChatGPT");
    expect(dialog().querySelector('[role="status"]')?.textContent).toMatch(/in your browser/i);

    await click("Cancel sign-in");
    expect(dialog().textContent).not.toContain("ChatGPT plan connected");
    expect(dialog().querySelector('[role="status"]')).toBeNull();

    tauri.responses.chatgpt_sign_in = () => ({
      ...noAccounts, accounts: [personal], active: personal.id, welcome: true,
    });
    await click("Continue with ChatGPT");
    expect(dialog().textContent).toContain("ChatGPT plan connected");
    await click("Got it");
    expect(dialog().textContent).not.toContain("ChatGPT plan connected");
    expectActiveAccount(personal.email, "Plan usage enabled");

    await click("Close");
    expect(input("OpenAI-compatible endpoint").value).toBe("http://localhost:8000/v1");
    expect(input("Model ID").value).toBe("draft-model");
    expect(button("Save").disabled).toBe(false);
  });

  it("switches accounts without granting plan access and shows local sign-out even if revocation is unconfirmed", async () => {
    tauri.responses.chatgpt_select_account = ({ id }) => ({ ...saved, active: id });
    tauri.responses.chatgpt_sign_out = ({ id }) => ({
      ...saved,
      active: null,
      accounts: saved.accounts.map((entry) => entry.id === id
        ? { ...entry, signed_in: false, plan_enabled: false }
        : entry),
      warning: "Signed out on this Mac. OpenAI did not confirm revocation. Disconnect Talksify in ChatGPT settings.",
    });
    await click("ChatGPT account");
    expectActiveAccount(personal.email, "Plan usage enabled");
    await click("Make active", account(work.email));
    expectActiveAccount(work.email, "Plan usage not enabled");
    expect(account(personal.email).textContent).not.toContain("Active");

    await click("Sign out", account(work.email));
    expect(dialog().querySelector('[role="alert"]')?.textContent).toMatch(/did not confirm revocation/);
    expect(account(work.email).textContent).toContain("Signed out");
    expect(account(work.email).textContent).not.toMatch(/Active|Plan usage/);
    expect(button("Sign in again", account(work.email)).disabled).toBe(false);
    expect(account(personal.email).textContent).toContain("Plan usage enabled");
  });

  it("keeps the active account on a mismatched browser sign-in and lets the user retry plan authorization", async () => {
    tauri.responses.chatgpt_sign_in = () => Promise.reject("The sign-in did not match the selected ChatGPT account.");
    await click("ChatGPT account");
    await click("Enable plan usage", account(work.email));
    expect(dialog().querySelector('[role="alert"]')?.textContent).toMatch(/did not match/);
    expect(dialog().textContent).not.toContain("ChatGPT plan connected");
    expectActiveAccount(personal.email, "Plan usage enabled");
    expect(account(work.email).textContent).toContain("Plan usage not enabled");

    tauri.responses.chatgpt_sign_in = ({ id }) => ({
      ...saved, active: id, accounts: [personal, { ...work, plan_enabled: true }],
    });
    await click("Enable plan usage", account(work.email));
    expect(dialog().querySelector('[role="alert"]')).toBeNull();
    expectActiveAccount(work.email, "Plan usage enabled");
    expect(account(work.email).textContent).not.toContain("Enable plan usage");
  });

  it("saves trimmed edits and numeric limits even after Advanced is collapsed", async () => {
    expect(input("OpenAI-compatible endpoint").value).toBe(initial.base_url);
    expect(input("Model ID").value).toBe(initial.model);
    expect(container.querySelector('[role="combobox"]')?.textContent).toContain("Medium");
    await edit("OpenAI-compatible endpoint", "  https://assistant.example/v1  ");
    await edit("Model ID", "  local-large  ");
    await click("Advanced");
    expect(input("Parallel page reads").value).toBe(String(initial.parallelism));
    expect(input("Maximum repair attempts").value).toBe(String(initial.max_repair_attempts));
    await edit("Parallel page reads", "7");
    await edit("Maximum repair attempts", "0");
    await click("Advanced");
    expect(button("Advanced").getAttribute("aria-expanded")).toBe("false");
    await click("Save");

    expect(tauri.save).toHaveBeenCalledWith({
      settings: {
        ...initial,
        base_url: "https://assistant.example/v1",
        model: "local-large",
        parallelism: 7,
        max_repair_attempts: 0,
      },
    });
    expect(tauri.close).toHaveBeenCalledTimes(1);
  });

  it.each([
    ["Server default", "default"],
    ["Off", "off"],
    ["Minimal", "minimal"],
    ["Low", "low"],
    ["Medium", "medium"],
    ["High", "high"],
    ["Extra high", "xhigh"],
    ["Max", "max"],
  ] as const)("saves the thinking level selected as %s", async (label, level) => {
    await click("Medium");
    await chooseOption(label);
    await click("Save");

    expect(tauri.save).toHaveBeenCalledWith({
      settings: { ...initial, thinking_level: level },
    });
  });

  it("keeps the draft and explains how to retry a refused endpoint change", async () => {
    tauri.save.mockRejectedValueOnce("Close Chat before changing the endpoint.");
    const endpoint = "http://localhost:8000/v1";
    await edit("OpenAI-compatible endpoint", endpoint);
    await edit("Model ID", "replacement");
    await click("Save");

    expect(container.querySelector('[role="alert"]')?.textContent).toMatch(/close chat/i);
    expect(tauri.close).not.toHaveBeenCalled();
    expect(input("OpenAI-compatible endpoint").value).toBe(endpoint);
    expect(input("Model ID").value).toBe("replacement");

    await click("Save");
    expect(tauri.save).toHaveBeenCalledTimes(2);
    expect(tauri.save).toHaveBeenLastCalledWith({
      settings: { ...initial, base_url: endpoint, model: "replacement" },
    });
    expect(tauri.close).toHaveBeenCalledTimes(1);
  });

  it.each([
    ["OpenAI-compatible endpoint", "ftp://localhost/v1", /HTTP or HTTPS/i],
    ["Model ID", "   ", /enter a model ID/i],
  ] as const)("explains an invalid %s without saving", async (label, value, feedback) => {
    await edit(label, value);
    await click("Save");

    expect(container.textContent).toMatch(feedback);
    expect(tauri.save).not.toHaveBeenCalled();
    expect(tauri.close).not.toHaveBeenCalled();
  });

  it.each([
    ["Parallel page reads", "0", /whole number of 1 or more/i],
    ["Maximum repair attempts", "1.5", /whole number of 0 or more/i],
    ["Maximum repair attempts", "", /whole number of 0 or more/i],
  ] as const)("reveals the error for %s set to '%s' in collapsed Advanced", async (label, value, feedback) => {
    await click("Advanced");
    await edit(label, value);
    await click("Advanced");
    await click("Save");

    expect(button("Advanced").getAttribute("aria-expanded")).toBe("true");
    expect(container.textContent).toMatch(feedback);
    expect(tauri.save).not.toHaveBeenCalled();
    expect(tauri.close).not.toHaveBeenCalled();
  });
});
