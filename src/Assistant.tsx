import { StrictMode, useCallback, useRef, useState, useSyncExternalStore } from "react";
import ReactDOM from "react-dom/client";
import { invoke } from "@tauri-apps/api/core";
import { emitTo, listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { A2uiSurface, type ReactCatalogComponent } from "@a2ui/react";
import { MessageProcessor, type SurfaceModel } from "@a2ui/web_core";
import { Loader2, Wrench } from "lucide-react";
import { MotionConfig, motion } from "motion/react";
import { z } from "zod";
import { talksifyCatalog } from "@/a2ui/catalog";
import { Text } from "@/components/ui/text";
import { ChatGptUsageLink } from "./ChatGptAccounts";
import { AppEvent, AppPayloadType, appPayloadSchema } from "./events";
import "./index.css";

export enum AssistantEvent {
  Event = "assistant-event",
  Action = "assistant-action",
}

export enum AssistantPayloadType {
  Message = "assistant-message",
  Thinking = "assistant-thinking",
  ToolCall = "assistant-tool-call",
  Idle = "assistant-idle",
  Busy = "assistant-busy",
  Outcome = "assistant-outcome",
}

const assistantOutcomeSchema = z.object({
  status: z.enum(["completed", "partial", "failed", "cancelled"]),
  accepted: z.number(),
  rejected: z.number(),
  failures: z.array(z.string()),
});

export type AssistantOutcome = z.infer<typeof assistantOutcomeSchema>;

const assistantPayloadSchema = z.discriminatedUnion("type", [
  z.object({
    type: z.literal(AssistantPayloadType.Message),
    data: z.record(z.unknown()),
  }),
  z.object({
    type: z.literal(AssistantPayloadType.Thinking),
  }),
  z.object({
    type: z.literal(AssistantPayloadType.ToolCall),
    data: z.string(),
  }),
  z.object({
    type: z.literal(AssistantPayloadType.Idle),
  }),
  z.object({
    type: z.literal(AssistantPayloadType.Busy),
  }),
  z.object({
    type: z.literal(AssistantPayloadType.Outcome),
    data: assistantOutcomeSchema,
  }),
]);

const CONTENT_HIDDEN = { opacity: 0, y: 8 };
const CONTENT_REVEALED = { opacity: 1, y: 0 };
const CONTENT_HIDE_TRANSITION = { duration: 0 };
const CONTENT_REVEAL_TRANSITION = { duration: 0.22, ease: [0.16, 1, 0.3, 1] as const };
type AssistantStatus =
  | { kind: AssistantPayloadType.Idle }
  | { kind: AssistantPayloadType.Thinking }
  | { kind: AssistantPayloadType.ToolCall; tool: string }
  | { kind: AssistantPayloadType.Outcome; outcome: AssistantOutcome };

function useSurfaces(processor: MessageProcessor<ReactCatalogComponent>) {
  const versionRef = useRef(0);
  const cacheRef = useRef<{
    version: number;
    surfaces: SurfaceModel<ReactCatalogComponent>[];
  }>({ version: -1, surfaces: [] });

  const subscribe = useCallback(
    (onStoreChange: () => void) => {
      const notify = () => {
        versionRef.current += 1;
        onStoreChange();
      };
      const createdSub = processor.onSurfaceCreated(notify);
      const deletedSub = processor.onSurfaceDeleted(notify);
      return () => {
        createdSub.unsubscribe();
        deletedSub.unsubscribe();
      };
    },
    [processor],
  );

  const getSnapshot = useCallback(() => {
    if (cacheRef.current.version !== versionRef.current) {
      cacheRef.current = {
        version: versionRef.current,
        surfaces: Array.from(processor.getSurfaces().values()),
      };
    }
    return cacheRef.current.surfaces;
  }, [processor]);

  return useSyncExternalStore(subscribe, getSnapshot);
}

function useAssistantEventBridge(
  processor: MessageProcessor<ReactCatalogComponent>,
  onStatusChange: (status: AssistantStatus) => void,
  onBusyChange: (busy: boolean) => void,
  onRevealChange: (revealed: boolean) => void,
) {
  const [usesChatGpt, setUsesChatGpt] = useState(false);
  const [planError, setPlanError] = useState("");
  const subscribe = useCallback(() => {
    let unlistenAssistant: (() => void) | undefined;
    let unlistenApp: (() => void) | undefined;
    let disposed = false;

    const assistantReady = listen<unknown>(AssistantEvent.Event, (event) => {
      const parsedEvent = assistantPayloadSchema.safeParse(event.payload);
      if (!parsedEvent.success) {
        return;
      }
      switch (parsedEvent.data.type) {
        case AssistantPayloadType.Message:
          processor.processMessagesWithErrors(parsedEvent.data.data);
          break;
        case AssistantPayloadType.Thinking:
          onStatusChange({ kind: AssistantPayloadType.Thinking });
          break;
        case AssistantPayloadType.ToolCall:
          onStatusChange({
            kind: AssistantPayloadType.ToolCall,
            tool: parsedEvent.data.data,
          });
          break;
        case AssistantPayloadType.Idle:
          onBusyChange(false);
          onStatusChange({ kind: AssistantPayloadType.Idle });
          break;
        case AssistantPayloadType.Busy:
          onBusyChange(true);
          break;
        case AssistantPayloadType.Outcome:
          onBusyChange(false);
          onStatusChange({
            kind: AssistantPayloadType.Outcome,
            outcome: parsedEvent.data.data,
          });
          break;
      }
    });

    let expanded = false;
    const appReady = listen<unknown>(AppEvent.App, (event) => {
      const parsedEvent = appPayloadSchema.safeParse(event.payload);
      if (!parsedEvent.success) {
        return;
      }
      if (parsedEvent.data.type === AppPayloadType.AssistantWindowExpanded) {
        expanded = true;
        onRevealChange(true);
      }
    });

    try {
      void getCurrentWindow()
        .isVisible()
        .then((visible) => {
          if (!disposed && !expanded && !visible) {
            onRevealChange(false);
          }
        });
    } catch {}

    void Promise.all([assistantReady, appReady]).then(([stopAssistant, stopApp]) => {
      if (disposed) {
        stopAssistant();
        stopApp();
      } else {
        unlistenAssistant = stopAssistant;
        unlistenApp = stopApp;
        void invoke<string>("assistant_provider").then(
          (provider) => setUsesChatGpt(provider === "openai"),
          () => setPlanError("Couldn’t check the assistant provider. Reopen Chat to try again."),
        );
      }
    });

    return () => {
      disposed = true;
      unlistenAssistant?.();
      unlistenApp?.();
    };
  }, [processor, onStatusChange, onBusyChange, onRevealChange]);

  useSyncExternalStore(subscribe, () => undefined);
  return { usesChatGpt, planError, setPlanError };
}

export function AssistantApp() {
  const [processor] = useState(
    () =>
      new MessageProcessor<ReactCatalogComponent>([talksifyCatalog], undefined, {
        version: "1.0",
        unifiedOutbound: true,
        outboundListener: (message) => {
          void emitTo({ kind: "App" }, AssistantEvent.Action, message);
        },
      }),
  );
  const [status, setStatus] = useState<AssistantStatus>({
    kind: AssistantPayloadType.Idle,
  });
  const [busyRejected, setBusyRejected] = useState(false);
  const [revealed, setRevealed] = useState(true);
  const surfaces = useSurfaces(processor);
  const { usesChatGpt, planError, setPlanError } = useAssistantEventBridge(
    processor, setStatus, setBusyRejected, setRevealed,
  );

  return (
    <MotionConfig reducedMotion="user">
      <motion.div
        initial={false}
        animate={revealed ? CONTENT_REVEALED : CONTENT_HIDDEN}
        transition={revealed ? CONTENT_REVEAL_TRANSITION : CONTENT_HIDE_TRANSITION}
        aria-hidden={!revealed}
        data-reveal-state={revealed ? "revealed" : "growing"}
        className="flex min-h-screen flex-col [--gutter:--spacing(12)]"
      >
        <div
          data-tauri-drag-region
          className="sticky top-0 z-20 flex min-h-12 shrink-0 flex-wrap items-center justify-end gap-x-3 bg-background pr-4 pl-20 text-xs text-muted-foreground"
        >
          {usesChatGpt && (
            <>
              <span data-tauri-drag-region>Using ChatGPT plan</span>
              <ChatGptUsageLink className="text-xs" onError={setPlanError} />
            </>
          )}
          {planError && <span role="alert" className="text-destructive wrap-anywhere">{planError}</span>}
        </div>
        <main className="@container flex flex-1 flex-col px-(--gutter) pt-2 pb-8 has-data-[slot=sidebar-wrapper]:p-0 [&>*>[data-slot=column]]:flex-1">
          {surfaces.map((surface) => (
            <A2uiSurface key={surface.id} surface={surface} />
          ))}
        </main>
      <footer
        role="status"
        aria-live="polite"
        className="sticky bottom-0 z-20 flex max-h-24 items-center gap-2 overflow-y-auto bg-card px-(--gutter) py-3 text-sm text-muted-foreground"
      >
        {status.kind === AssistantPayloadType.Thinking && (
          <>
            <Loader2 className="size-3.5 shrink-0 animate-spin" aria-hidden="true" />
            <span>Thinking...</span>
          </>
        )}
        {status.kind === AssistantPayloadType.ToolCall && (
          <>
            <Wrench className="size-3.5 shrink-0" aria-hidden="true" />
            <span>
              Running <code className="font-mono text-foreground">{status.tool}</code>
            </span>
          </>
        )}
        {status.kind === AssistantPayloadType.Outcome && (
          <Text size="sm" color="muted" wrapMode="breakWord" className="min-w-0 self-start">
            {status.outcome.status} · {status.outcome.accepted} accepted ·{" "}
            {status.outcome.rejected} rejected
            {status.outcome.failures.length > 0 && (
              <span className={usesChatGpt ? "text-foreground wrap-anywhere" : undefined}>
                : {status.outcome.failures.join("; ")}
              </span>
            )}
          </Text>
        )}
        {status.kind === AssistantPayloadType.Idle && <span>Ready</span>}
        {busyRejected && (
          <span className="ml-auto text-destructive">
            Busy — wait for the current request to finish
          </span>
        )}
      </footer>
      </motion.div>
    </MotionConfig>
  );
}

const rootElement = document.getElementById("root");
if (rootElement) {
  ReactDOM.createRoot(rootElement).render(
    <StrictMode>
      <AssistantApp />
    </StrictMode>,
  );
}
