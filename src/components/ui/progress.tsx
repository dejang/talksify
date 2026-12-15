import { Progress as ProgressPrimitive } from "@base-ui/react/progress"
import { cn } from "cn"
import { z } from "zod"
import {
  DynamicNumberSchema,
  DynamicStringSchema,
  spec,
} from "@a2ui/web_core/v1_0"
import { createComponentImplementation } from "@a2ui/react"
import { Text } from "./text"

function Progress({
  className,
  children,
  value,
  ...props
}: ProgressPrimitive.Root.Props) {
  return (
    <ProgressPrimitive.Root
      value={value}
      data-slot="progress"
      className={cn("flex min-w-24 flex-wrap gap-3", className)}
      {...props}
    >
      {children}
      <ProgressTrack>
        <ProgressIndicator />
      </ProgressTrack>
    </ProgressPrimitive.Root>
  )
}

function ProgressTrack({ className, ...props }: ProgressPrimitive.Track.Props) {
  return (
    <ProgressPrimitive.Track
      className={cn(
        "relative flex h-0.5 w-full items-center overflow-x-hidden shadow-[inset_0_-1px_var(--input)]",
        className
      )}
      data-slot="progress-track"
      {...props}
    />
  )
}

function ProgressIndicator({
  className,
  ...props
}: ProgressPrimitive.Indicator.Props) {
  return (
    <ProgressPrimitive.Indicator
      data-slot="progress-indicator"
      className={cn("h-full bg-primary transition-all", className)}
      {...props}
    />
  )
}

function ProgressLabel({ className, ...props }: ProgressPrimitive.Label.Props) {
  return (
    <ProgressPrimitive.Label
      className={cn("text-sm font-medium", className)}
      data-slot="progress-label"
      {...props}
    />
  )
}

function ProgressValue({ className, ...props }: ProgressPrimitive.Value.Props) {
  return (
    <ProgressPrimitive.Value
      className={cn(
        "ml-auto text-sm text-muted-foreground tabular-nums",
        className
      )}
      data-slot="progress-value"
      {...props}
    />
  )
}

export {
  Progress,
  ProgressTrack,
  ProgressIndicator,
  ProgressLabel,
  ProgressValue,
}

const progressApi = {
  name: "Progress",
  schema: spec(
    z
      .object({
        value: DynamicNumberSchema.describe(
          "REF:#/$defs/DynamicNumber|Completion percentage from 0 to 100.",
        ),
        label: DynamicStringSchema.describe(
          "REF:#/$defs/DynamicString|Optional text label shown above the progress bar.",
        ).optional(),
        showValue: z
          .boolean()
          .default(false)
          .describe("Shows the numeric percentage next to the bar.")
          .optional(),
      })
      .strict(),
    { mixins: [] },
  ),
};

export const TalksifyProgress = createComponentImplementation(
  progressApi,
  ({ props }) => {
    return (
      <Progress value={props.value}>
        {props.label ? (
          <ProgressLabel>
            <Text size="sm" weight="medium">
              {props.label}
            </Text>
          </ProgressLabel>
        ) : null}
        {props.showValue ? (
          <ProgressValue>
            {(formattedValue) => (
              <Text size="sm" color="muted">
                {formattedValue ?? `${props.value}%`}
              </Text>
            )}
          </ProgressValue>
        ) : null}
      </Progress>
    );
  },
);
