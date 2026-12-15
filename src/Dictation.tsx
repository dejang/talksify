import { StrictMode, useCallback, useEffect, useMemo, useState, type ComponentProps } from "react";
import ReactDOM from "react-dom/client";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { Wrench } from "lucide-react";
import { AnimatePresence, MotionConfig, motion } from "motion/react";
import { curveBasis, line } from "d3-shape";
import { clsx } from "clsx";
import { z } from "zod";
import { AppEvent, AppPayloadType, appPayloadSchema } from "./events";
import "./index.css";

const assistantStatusSchema = z.discriminatedUnion("type", [
  z.object({ type: z.literal("assistant-thinking") }),
  z.object({ type: z.literal("assistant-tool-call"), data: z.string() }),
]);

type DictationMode = "idle" | "capturing" | "transcribing";

type AssistantProgress = {
  text: string;
  activeTool: string | null;
};

type DictationStage =
  | { kind: "capturing" }
  | { kind: "transcribing" }
  | { kind: "processing"; text: string; activeTool: string | null }
  | { kind: "done" };

const EASE_OUT = [0.16, 1, 0.3, 1] as const;
const EASE_EXIT = [0.2, 0, 0, 1] as const;

const PILL_TRANSITION = {
  layout: { duration: 0.24, ease: EASE_OUT },
  opacity: { duration: 0.14, ease: EASE_EXIT },
  scale: { duration: 0.14, ease: EASE_EXIT },
};

const PILL_SHAPE = { borderRadius: 12, boxShadow: "0px 6px 18px -4px rgba(12, 12, 20, 0.5)" };
const PILL_VISIBLE = { opacity: 1, scale: 1 };
const PILL_DONE = { opacity: 0, scale: 0.96 };

const METER_INITIAL = { opacity: 0, scaleY: 0.5 };
const METER_ANIMATE = { opacity: 1, scaleY: 1 };
const METER_EXIT = { opacity: 0, scaleY: 0.4 };
const METER_TRANSITION = { duration: 0.16, ease: EASE_EXIT };

const TEXT_INITIAL = { opacity: 0, y: 4 };
const TEXT_ANIMATE = { opacity: 1, y: 0 };
const TEXT_EXIT = { opacity: 0, y: -3 };
const TEXT_TRANSITION = { duration: 0.2, ease: EASE_OUT };

const TOOL_INITIAL = { opacity: 0, y: 3 };
const TOOL_ANIMATE = { opacity: 1, y: 0 };
const TOOL_EXIT = { opacity: 0, y: -2 };
const TOOL_TRANSITION = { duration: 0.16, ease: EASE_OUT };

const LISTENING_ECHOES = [0.58, 0.26];
const WORKING_WAVE = [0, 0, 0, 0, 0, 0, 0.5, 0.65, 0.75, 0.8, 0.75, 0.65, 0.5, 0, 0, 0, 0, 0, 0];
const drawEdge = line<[number, number]>().curve(curveBasis);

export function DictationApp({ meterBars = 13 }: { meterBars?: number }) {
  const [levels, setLevels] = useState<number[]>(() => Array<number>(meterBars).fill(0));
  const [mode, setMode] = useState<DictationMode>("capturing");
  const [assistantProgress, setAssistantProgress] = useState<AssistantProgress | null>(null);

  useEffect(() => {
    try {
      void getCurrentWindow().show();
    } catch {}
  }, []);

  useEffect(() => {
    let disposed = false;
    let unlistenLevel: (() => void) | undefined;
    let unlistenApp: (() => void) | undefined;
    let unlistenAssistant: (() => void) | undefined;

    void listen<number>(AppEvent.AudioLevel, (event) => {
      setLevels((prev) => [...prev.slice(1), event.payload]);
    }).then((fn) => {
      if (disposed) {
        fn();
      } else {
        unlistenLevel = fn;
      }
    });

    void listen<unknown>(AppEvent.App, (event) => {
      const parsed = appPayloadSchema.safeParse(event.payload);
      if (!parsed.success) {
        return;
      }
      switch (parsed.data.type) {
        case AppPayloadType.DictationStarted:
          setLevels(Array<number>(meterBars).fill(0));
          setMode("capturing");
          break;
        case AppPayloadType.DictationTranscribing:
          setMode("transcribing");
          break;
        case AppPayloadType.DictationStopped:
          setMode("idle");
          break;
        case AppPayloadType.AssistantStarted:
          setMode("idle");
          setAssistantProgress({
            text: parsed.data.data,
            activeTool: null,
          });
          break;
        case AppPayloadType.AssistantWindowExpanded:
        case AppPayloadType.AssistantClosed:
          setAssistantProgress(null);
          setMode((prev) => (prev === "capturing" ? prev : "idle"));
          break;
      }
    }).then((fn) => {
      if (disposed) {
        fn();
      } else {
        unlistenApp = fn;
      }
    });

    void listen<unknown>(AppEvent.Assistant, (event) => {
      const parsed = assistantStatusSchema.safeParse(event.payload);
      if (!parsed.success) {
        return;
      }
      if (parsed.data.type === "assistant-thinking") {
        setAssistantProgress((prev) => (prev ? { ...prev, activeTool: null } : prev));
      } else {
        const tool = parsed.data.data;
        setAssistantProgress((prev) => (prev ? { ...prev, activeTool: tool } : prev));
      }
    }).then((fn) => {
      if (disposed) {
        fn();
      } else {
        unlistenAssistant = fn;
      }
    });

    return () => {
      disposed = true;
      unlistenLevel?.();
      unlistenApp?.();
      unlistenAssistant?.();
    };
  }, [meterBars]);

  const stage: DictationStage = useMemo(
    () =>
      mode === "capturing"
        ? { kind: "capturing" }
        : mode === "transcribing"
          ? { kind: "transcribing" }
          : assistantProgress
            ? {
                kind: "processing",
                text: assistantProgress.text,
                activeTool: assistantProgress.activeTool,
              }
            : { kind: "done" },
    [mode, assistantProgress],
  );

  return (
    <MotionConfig reducedMotion="user">
      <div className="flex h-screen items-end justify-center px-4 pb-4">
        <Overlay levels={levels} stage={stage} />
      </div>
    </MotionConfig>
  );
}

function Overlay({ levels, stage }: { levels: number[]; stage: DictationStage }) {
  const isProcessing = stage.kind === "processing";
  const isDone = stage.kind === "done";
  const handleAnimationComplete = useCallback(() => {
    if (isDone) {
      try {
        void getCurrentWindow().hide();
      } catch {}
    }
  }, [isDone]);

  return (
    <motion.div
      layout
      initial={false}
      animate={isDone ? PILL_DONE : PILL_VISIBLE}
      transition={PILL_TRANSITION}
      onAnimationComplete={handleAnimationComplete}
      data-stage={stage.kind}
      className={clsx(
        "relative text-foreground select-none",
        isProcessing ? "w-72" : "h-13.5 w-52",
      )}
    >
      <motion.div
        layout
        transition={PILL_TRANSITION}
        style={PILL_SHAPE}
        className={clsx(
          "absolute inset-x-0 bottom-0 border bg-background",
          isProcessing ? "top-0" : "top-6",
        )}
      />
      <AnimatePresence mode="wait" initial={false}>
        {stage.kind === "capturing" && (
          <motion.div
            key="capturing"
            initial={METER_INITIAL}
            animate={METER_ANIMATE}
            exit={METER_EXIT}
            transition={METER_TRANSITION}
            className="relative"
          >
            <VoiceEdge
              role="meter"
              aria-label="Microphone level"
              aria-valuemin={0}
              aria-valuemax={1}
              aria-valuenow={levels[levels.length - 1]}
              levels={levels}
              width={208}
              height={54}
              baseline={25}
              echoes={LISTENING_ECHOES}
            />
          </motion.div>
        )}

        {stage.kind === "processing" && (
          <motion.div
            key="processing"
            initial={TEXT_INITIAL}
            animate={TEXT_ANIMATE}
            exit={TEXT_EXIT}
            transition={TEXT_TRANSITION}
            className="relative px-4 pt-2.5 pb-2.75"
          >
            <div
              className="absolute inset-x-0 -top-3.25 h-3.5 overflow-hidden mask-x-from-84% mask-x-to-96%"
              aria-hidden="true"
            >
              <VoiceEdge
                className="dictation-wave"
                levels={WORKING_WAVE}
                width={288}
                height={14}
                baseline={14}
              />
            </div>
            <p className="relative -mb-1 line-clamp-2 pb-1 text-[15px] leading-4.75">{stage.text}</p>
            <div
              role="status"
              aria-live="polite"
              className="relative mt-px flex min-h-4.25 items-center gap-1.25 text-[13px] leading-4.25 text-muted-foreground"
            >
              <AnimatePresence mode="wait" initial={false}>
                {stage.activeTool && (
                  <motion.span
                    key={stage.activeTool}
                    initial={TOOL_INITIAL}
                    animate={TOOL_ANIMATE}
                    exit={TOOL_EXIT}
                    transition={TOOL_TRANSITION}
                    className="flex min-w-0 items-center gap-1.25"
                  >
                    <Wrench className="size-3 shrink-0" aria-hidden="true" />
                    <span className="truncate">
                      Running <code className="font-mono text-[11.5px] text-foreground">{stage.activeTool}</code>
                    </span>
                  </motion.span>
                )}
              </AnimatePresence>
            </div>
          </motion.div>
        )}
      </AnimatePresence>
    </motion.div>
  );
}

function VoiceEdge({
  levels,
  width,
  height,
  baseline,
  echoes = [],
  ...props
}: ComponentProps<"svg"> & {
  levels: number[];
  width: number;
  height: number;
  baseline: number;
  echoes?: number[];
}) {
  const inset = PILL_SHAPE.borderRadius;
  const step = (width - 2 * inset) / (levels.length + 3);
  const loudest = Math.max(0.8, ...levels);
  const edge = (scale: number, y: number) =>
    drawEdge(
      [0, 0, ...levels, 0, 0].map((level, slot): [number, number] => [
        inset + slot * step,
        y - (level / loudest) ** 4 * (baseline - 4) * scale,
      ]),
    ) ?? "";
  return (
    <svg width={width} height={height} {...props}>
      <defs>
        <linearGradient id="voice-fade" gradientUnits="userSpaceOnUse">
          <stop offset="4%" stopColor="var(--chart-1)" stopOpacity={0} />
          <stop offset="16%" stopColor="var(--chart-1)" />
          <stop offset="84%" stopColor="var(--chart-1)" />
          <stop offset="96%" stopColor="var(--chart-1)" stopOpacity={0} />
        </linearGradient>
      </defs>
      <path d={edge(1, baseline)} className="fill-background" />
      {echoes.map((scale, index) => (
        <path
          key={scale}
          d={edge(scale, baseline + (index + 1) * 6)}
          fill="none"
          stroke="url(#voice-fade)"
          strokeOpacity={0.32}
        />
      ))}
      <path d={edge(1, baseline)} fill="none" stroke="url(#voice-fade)" strokeWidth={1.5} />
    </svg>
  );
}

const rootElement = document.getElementById("root");
if (rootElement) {
  ReactDOM.createRoot(rootElement).render(
    <StrictMode>
      <DictationApp />
    </StrictMode>,
  );
}
