import { Slider as SliderPrimitive } from "@base-ui/react/slider"
import { cn } from "cn"
import { z } from "zod"
import { DynamicNumberSchema, spec } from "@a2ui/web_core/v1_0"
import { createComponentImplementation } from "@a2ui/react"

function Slider({
  className,
  defaultValue,
  value,
  min = 0,
  max = 100,
  ...props
}: SliderPrimitive.Root.Props) {
  const _values = Array.isArray(value)
    ? value
    : Array.isArray(defaultValue)
      ? defaultValue
      : [min, max]

  return (
    <SliderPrimitive.Root
      className={cn("data-horizontal:w-full data-vertical:h-full", className)}
      data-slot="slider"
      defaultValue={defaultValue}
      value={value}
      min={min}
      max={max}
      thumbAlignment="edge"
      {...props}
    >
      <SliderPrimitive.Control className="relative flex w-full touch-none items-center select-none data-disabled:opacity-50 data-horizontal:min-h-7 data-vertical:h-full data-vertical:min-h-40 data-vertical:w-auto data-vertical:flex-col">
        <SliderPrimitive.Track
          data-slot="slider-track"
          className="relative grow overflow-hidden bg-border select-none data-horizontal:h-4.5 data-horizontal:w-full data-horizontal:[clip-path:polygon(0_calc(50%-1px),100%_0,100%_100%,0_calc(50%+1px))] data-vertical:h-full data-vertical:w-1"
        >
          <SliderPrimitive.Indicator
            data-slot="slider-range"
            className="bg-primary select-none data-horizontal:h-full data-vertical:w-full"
          />
        </SliderPrimitive.Track>
        {Array.from({ length: _values.length }, (_, index) => (
          <SliderPrimitive.Thumb
            data-slot="slider-thumb"
            key={index}
            className="relative block h-7 w-0.75 shrink-0 rounded-[1.5px] bg-foreground ring-ring/50 transition-[height] select-none after:absolute after:-inset-x-3.5 after:-inset-y-2 hover:h-8.5 focus-visible:ring-3 focus-visible:outline-hidden disabled:pointer-events-none disabled:opacity-50 data-[orientation=vertical]:h-0.75 data-[orientation=vertical]:w-7"
          />
        ))}
      </SliderPrimitive.Control>
    </SliderPrimitive.Root>
  )
}

export { Slider }

const sliderApi = {
  name: "Slider",
  schema: spec(
    z
      .object({
        value: DynamicNumberSchema.describe(
          "REF:#/$defs/DynamicNumber|The current numeric value. Bind it to a renderer-owned path under /ui/; the agent must not write to this path.",
        ).optional(),
        min: DynamicNumberSchema.describe(
          "REF:#/$defs/DynamicNumber|Minimum value. Defaults to 0.",
        ).optional(),
        max: DynamicNumberSchema.describe(
          "REF:#/$defs/DynamicNumber|Maximum value. Defaults to 100.",
        ).optional(),
      })
      .strict(),
    { mixins: [] },
  ),
};

export const TalksifySlider = createComponentImplementation(
  sliderApi,
  ({ props }) => {
    return (
      <Slider
        value={props.value != null ? [props.value] : undefined}
        min={props.min}
        max={props.max}
        onValueChange={(values) =>
          props.setValue?.(Array.isArray(values) ? values[0] : values)
        }
      />
    );
  },
);
