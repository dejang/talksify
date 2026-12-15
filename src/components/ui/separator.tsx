"use client"

import { Separator as SeparatorPrimitive } from "@base-ui/react/separator"
import { cn } from "cn"
import { z } from "zod"
import { spec } from "@a2ui/web_core/v1_0"
import { createComponentImplementation } from "@a2ui/react"

function Separator({
  className,
  orientation = "horizontal",
  ...props
}: SeparatorPrimitive.Props) {
  return (
    <SeparatorPrimitive
      data-slot="separator"
      orientation={orientation}
      className={cn(
        "shrink-0 bg-border data-horizontal:h-px data-horizontal:w-full data-vertical:w-px data-vertical:self-stretch",
        className
      )}
      {...props}
    />
  )
}

export { Separator }

const separatorApi = {
  name: "Separator",
  schema: spec(
    z
      .object({
        orientation: z
          .enum(["horizontal", "vertical"])
          .default("horizontal")
          .describe("Direction of the divider line.")
          .optional(),
      })
      .strict(),
    { mixins: [] },
  ),
};

export const TalksifySeparator = createComponentImplementation(
  separatorApi,
  ({ props }) => {
    return <Separator orientation={props.orientation} />;
  },
);
