import { StrictMode, useCallback, useEffect, useState, type ChangeEvent, type FormEvent } from "react";
import ReactDOM from "react-dom/client";
import { Field } from "@base-ui/react/field";
import { Form } from "@base-ui/react/form";
import { invoke } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { ChevronDown, ChevronRight } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Collapsible, CollapsibleContent, CollapsibleTrigger } from "@/components/ui/collapsible";
import {
  DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuRadioGroup,
  DropdownMenuRadioItem, DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
import { Input } from "@/components/ui/input";
import { RadioGroup, RadioGroupItem } from "@/components/ui/radio-group";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { ChatGptAccounts } from "./ChatGptAccounts";
import "./index.css";

const browseTrigger = <Button type="button" size="sm" variant="outline" />;

const thinkingLevels = {
  default: "Server default",
  off: "Off",
  minimal: "Minimal",
  low: "Low",
  medium: "Medium",
  high: "High",
  xhigh: "Extra high",
  max: "Max",
};

type AssistantSettings = {
  provider: "local" | "openai";
  openai_model: string | null;
  base_url: string | null;
  model: string | null;
  thinking_level: keyof typeof thinkingLevels;
  parallelism: number;
  max_repair_attempts: number;
};

type Draft = Pick<AssistantSettings, "thinking_level"> & {
  parallelism: string;
  max_repair_attempts: string;
};

type Catalog = {
  models: { slug: string; display_name: string | null }[];
} & ({ account_id: string; email: string | null } | { account_id: null; email: null });

function useModelCatalog(provider: AssistantSettings["provider"], source: {
  enabled: boolean;
  endpoint?: string;
  empty: string;
}) {
  const { enabled, endpoint, empty } = source;
  const [result, setResult] = useState<Catalog | string>();
  const [revision, setRevision] = useState(0);
  const refresh = useCallback(() => setRevision(current => current + 1), []);

  useEffect(() => {
    setResult(undefined);
    if (!enabled) return;
    let disposed = false;
    queueMicrotask(() => {
      if (disposed) return;
      void invoke<Catalog>("provider_models", { connection: { provider, base_url: endpoint } }).then(
        catalog => {
          if (!disposed) setResult(catalog);
        },
        reason => {
          if (!disposed) setResult(String(reason));
        },
      );
    });
    return () => {
      disposed = true;
    };
  }, [provider, endpoint, enabled, revision]);

  const catalog = typeof result === "object" ? result : undefined;
  const error = typeof result === "string" ? result : catalog?.models.length === 0 ? empty : "";
  return { catalog, error, refresh };
}

const limits = [
  { name: "parallelism", label: "Parallel page reads", min: 1, max: Number.MAX_SAFE_INTEGER },
  { name: "max_repair_attempts", label: "Maximum repair attempts", min: 0, max: 4_294_967_295 },
] as const;

export function SettingsForm({ initial }: { initial: AssistantSettings }) {
  const [provider, setProvider] = useState(initial.provider ?? "local");
  const [baseUrl, setBaseUrl] = useState(initial.base_url ?? "");
  const [localModel, setLocalModel] = useState(initial.model ?? "");
  const [openAiModel, setOpenAiModel] = useState(initial.openai_model ?? null);
  const [changingAccount, setChangingAccount] = useState(false);
  const [advanced, setAdvanced] = useState(false);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState("");
  const [browsing, setBrowsing] = useState(false);
  const source = {
    local: {
      enabled: browsing,
      endpoint: baseUrl.trim(),
      empty: "This endpoint lists no models.",
      manual: true,
    },
    openai: {
      enabled: !changingAccount,
      empty: "No models are available for this ChatGPT account.",
      manual: false,
    },
  }[provider];
  const { catalog, error: catalogError, refresh } = useModelCatalog(provider, source);
  const activeAccount = catalog?.account_id ? catalog : catalogError ? null : undefined;
  const selected = source.manual ? undefined : catalog?.models.find(model => model.slug === openAiModel);
  const canSave = !saving && (source.manual || (source.enabled && !!selected));

  const changeUrl = useCallback((event: ChangeEvent<HTMLInputElement>) => setBaseUrl(event.currentTarget.value), []);
  const changeLocalModel = useCallback((event: ChangeEvent<HTMLInputElement>) => setLocalModel(event.currentTarget.value), []);
  const chooseLocalModel = useCallback((slug: string) => {
    setLocalModel(slug);
    setError("");
  }, []);
  const changeOpenAiModel = useCallback((slug: string | null) => {
    setOpenAiModel(slug);
    setError("");
  }, []);
  const changeAccount = useCallback((pending: boolean) => {
    setChangingAccount(pending);
    setError("");
    if (!pending) refresh();
  }, [refresh]);

  const clearError = useCallback(() => setError(""), []);
  const close = useCallback(() => getCurrentWindow().close(), []);
  const revealInvalidLimits = useCallback((event: FormEvent<HTMLFormElement>) => {
    if (event.currentTarget.querySelector('input[type="number"]:invalid')) {
      setAdvanced(true);
    }
  }, []);

  const save = useCallback(async (values: Draft) => {
    if (!canSave) return;
    setError("");
    setSaving(true);
    const settings: AssistantSettings = {
      provider,
      openai_model: openAiModel,
      base_url: baseUrl.trim() || initial.base_url,
      model: localModel.trim() || initial.model,
      thinking_level: values.thinking_level,
      parallelism: Number(values.parallelism),
      max_repair_attempts: Number(values.max_repair_attempts),
    };
    try {
      await invoke("save_assistant_settings", { settings });
      await close();
    } catch (err) {
      setError(String(err));
      setSaving(false);
    }
  }, [canSave, provider, openAiModel, initial, baseUrl, localModel, close]);

  return (
    <Form<Draft>
      className="mx-auto flex h-screen max-w-xl flex-col overflow-y-auto px-6 py-4"
      onFormSubmit={save}
      onSubmitCapture={revealInvalidLimits}
      onChange={clearError}
    >
      <div className="mb-3 grid grid-cols-[1fr_auto] items-center gap-x-3 gap-y-1">
        <h1 className="text-2xl font-bold">Assistant</h1>
        <ChatGptAccounts
          disabled={saving}
          active={provider === "openai" ? activeAccount : undefined}
          onChanging={changeAccount}
        />
      </div>
      <fieldset disabled={saving} className="grid min-w-0 shrink-0 gap-3">
        <Field.Root name="provider" className="flex items-center justify-between gap-4">
          <span id="provider" className="font-semibold">Provider</span>
          <RadioGroup
            aria-labelledby="provider"
            className="flex h-9 w-auto items-center gap-5"
            value={provider}
            onValueChange={setProvider}
            disabled={saving}
          >
            <Field.Item>
              <Field.Label className="inline-flex items-center gap-2">
                <RadioGroupItem value="local" /> Local
              </Field.Label>
            </Field.Item>
            <Field.Item>
              <Field.Label className="inline-flex items-center gap-2">
                <RadioGroupItem value="openai" /> OpenAI
              </Field.Label>
            </Field.Item>
          </RadioGroup>
        </Field.Root>
        {provider === "openai" && (
          <>
            {catalogError ? (
              <div className="flex items-center justify-between gap-3">
                <p role="alert" className="text-destructive wrap-anywhere">{catalogError}</p>
                <Button type="button" size="sm" variant="outline" onClick={refresh}>Try again</Button>
              </div>
            ) : catalog ? (
              <Field.Root key="openai_model" name="openai_model" className="min-w-0">
                <Field.Label className="font-semibold">OpenAI model</Field.Label>
                <Select<string> value={selected?.slug ?? null} onValueChange={changeOpenAiModel} disabled={saving}>
                  <SelectTrigger className="w-full">
                    <SelectValue placeholder="Choose a model">{selected?.display_name ?? selected?.slug}</SelectValue>
                  </SelectTrigger>
                  <SelectContent className="data-[align-trigger=true]:max-h-[calc(100vh-2rem)]">
                    {catalog.models.map(({ slug, display_name }) => (
                      <SelectItem key={slug} value={slug}>{display_name ?? slug}</SelectItem>
                    ))}
                  </SelectContent>
                </Select>
                {openAiModel && !selected && (
                  <p role="alert" className="text-sm text-destructive wrap-anywhere">
                    {openAiModel} is unavailable for this account. Choose another model.
                  </p>
                )}
              </Field.Root>
            ) : (
              <p role="status" className="text-muted-foreground">Loading OpenAI models…</p>
            )}
            <p id="openai-privacy" className="text-sm">
              Talksify can send prompts, conversation history and tool output, including local command output
              and page contents, to OpenAI. Requests use your ChatGPT plan or credits.
            </p>
          </>
        )}
        {provider === "local" && (
          <>
            <Field.Root name="base_url">
              <Field.Label className="font-semibold">OpenAI-compatible endpoint</Field.Label>
              <Input
                required
                type="url"
                pattern="https?://.+"
                autoComplete="off"
                spellCheck={false}
                value={baseUrl}
                onChange={changeUrl}
                placeholder="http://localhost:11434/v1"
              />
              <Field.Description className="text-sm text-muted-foreground">Requires the OpenAI Responses API.</Field.Description>
              <Field.Error className="text-sm text-destructive">Enter an HTTP or HTTPS URL.</Field.Error>
            </Field.Root>
            <Field.Root name="model">
              <Field.Label className="font-semibold">Model ID</Field.Label>
              <div className="flex items-center gap-3">
                <Input
                  required
                  pattern=".*\S.*"
                  autoComplete="off"
                  spellCheck={false}
                  value={localModel}
                  onChange={changeLocalModel}
                  placeholder="qwen3"
                />
                <DropdownMenu open={browsing} onOpenChange={setBrowsing}>
                  <DropdownMenuTrigger
                    disabled={saving || !baseUrl.trim()}
                    render={browseTrigger}
                  >
                    Browse models <ChevronDown aria-hidden="true" />
                  </DropdownMenuTrigger>
                  <DropdownMenuContent align="end" className="w-72 max-w-[calc(100vw-3rem)]">
                    {catalogError ? (
                      <>
                        <p role="status" className="p-2 text-sm">{catalogError} You can enter a model ID manually.</p>
                        <DropdownMenuItem closeOnClick={false} onClick={refresh}>Try again</DropdownMenuItem>
                      </>
                    ) : catalog ? (
                      <DropdownMenuRadioGroup value={localModel} onValueChange={chooseLocalModel}>
                        {catalog.models.map(({ slug, display_name }) => (
                          <DropdownMenuRadioItem key={slug} value={slug} closeOnClick>
                            <span className="min-w-0 wrap-anywhere">
                              {display_name || slug}
                              {display_name && display_name !== slug && (
                                <span className="block text-sm text-muted-foreground">{slug}</span>
                              )}
                            </span>
                          </DropdownMenuRadioItem>
                        ))}
                      </DropdownMenuRadioGroup>
                    ) : (
                      <p role="status" className="p-2 text-sm">Loading models…</p>
                    )}
                  </DropdownMenuContent>
                </DropdownMenu>
              </div>
              <Field.Error className="text-sm text-destructive">Enter a model ID.</Field.Error>
            </Field.Root>
          </>
        )}
        <Field.Root name="thinking_level" className="flex items-center justify-between gap-4">
          <Field.Label className="font-semibold">Thinking level</Field.Label>
          <Select items={thinkingLevels} defaultValue={initial.thinking_level} disabled={saving}>
            <SelectTrigger className="w-40">
              <SelectValue />
            </SelectTrigger>
            <SelectContent className="data-[align-trigger=true]:max-h-[calc(100vh-2rem)]">
              {Object.entries(thinkingLevels).map(([value, label]) => (
                <SelectItem key={value} value={value}>{label}</SelectItem>
              ))}
            </SelectContent>
          </Select>
        </Field.Root>
        <Collapsible open={advanced} onOpenChange={setAdvanced}>
          <CollapsibleTrigger className="group flex h-9 items-center gap-1.5 rounded-sm font-semibold hover:underline focus-visible:outline-2 focus-visible:outline-ring">
            <ChevronRight className="size-4 group-aria-expanded:rotate-90 motion-safe:transition-transform" aria-hidden="true" />
            Advanced
          </CollapsibleTrigger>
          <CollapsibleContent keepMounted>
            <div className="grid gap-2 pt-1 pl-5">
              {limits.map(({ name, label, min, max }) => (
                <Field.Root key={name} name={name} className="grid grid-cols-[1fr_5rem] items-center gap-x-4">
                  <Field.Label>{label}</Field.Label>
                  <Input
                    type="number"
                    required
                    min={min}
                    max={max}
                    defaultValue={initial[name]}
                    className="text-right tabular-nums"
                  />
                  <Field.Error className="col-span-2 text-sm text-destructive">
                    <Field.Validity>
                      {({ validity }) => validity.rangeOverflow
                        ? `Enter a number no greater than ${max}.`
                        : `Enter a whole number of ${min} or more.`}
                    </Field.Validity>
                  </Field.Error>
                </Field.Root>
              ))}
            </div>
          </CollapsibleContent>
        </Collapsible>
      </fieldset>
      <div className="mt-auto pt-3">
        {error && <p role="alert" className="mb-3 text-destructive wrap-anywhere">{error}</p>}
        <div className="flex justify-end gap-3 border-t pt-4">
          <Button type="button" variant="outline" disabled={saving} onClick={close}>
            Cancel
          </Button>
          <Button type="submit" disabled={!canSave} aria-describedby={provider === "openai" ? "openai-privacy" : undefined}>
            {saving ? "Saving…" : "Save"}
          </Button>
        </div>
      </div>
    </Form>
  );
}

export function SettingsApp() {
  const [initial, setInitial] = useState<AssistantSettings>();
  const [error, setError] = useState("");

  useEffect(() => {
    let disposed = false;
    invoke<AssistantSettings>("load_assistant_settings").then(
      (settings) => {
        if (!disposed) setInitial(settings);
      },
      (err) => {
        if (!disposed) setError(String(err));
      },
    );
    return () => {
      disposed = true;
    };
  }, []);

  if (initial) return <SettingsForm initial={initial} />;
  if (error) return <p role="alert" className="p-8 text-destructive wrap-anywhere">{error}</p>;
  return <p role="status" className="p-8 text-muted-foreground">Loading settings…</p>;
}

const rootElement = document.getElementById("root");
if (rootElement) {
  ReactDOM.createRoot(rootElement).render(
    <StrictMode>
      <SettingsApp />
    </StrictMode>,
  );
}
