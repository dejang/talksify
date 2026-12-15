import { z } from "zod";

export enum AppEvent {
  App = "app-event",
  AudioLevel = "audio-level",
  Assistant = "assistant-event",
  AssistantAction = "assistant-action",
}

export enum AppPayloadType {
  DictationStarted = "dictation-started",
  DictationTranscribing = "dictation-transcribing",
  DictationStopped = "dictation-stopped",
  AssistantStarted = "assistant-started",
  AssistantWindowExpanded = "assistant-window-expanded",
  AssistantClosed = "assistant-closed",
}

export const appPayloadSchema = z.discriminatedUnion("type", [
  z.object({ type: z.literal(AppPayloadType.DictationStarted) }),
  z.object({ type: z.literal(AppPayloadType.DictationTranscribing) }),
  z.object({ type: z.literal(AppPayloadType.DictationStopped) }),
  z.object({ type: z.literal(AppPayloadType.AssistantStarted), data: z.string() }),
  z.object({ type: z.literal(AppPayloadType.AssistantWindowExpanded) }),
  z.object({ type: z.literal(AppPayloadType.AssistantClosed) }),
]);
