import { z } from "zod";
import {
  ChildListSchema,
  spec,
} from "@a2ui/web_core/v1_0";
import { createComponentImplementation } from "@a2ui/react"
import { cva, type VariantProps } from "class-variance-authority"
import { cn } from "cn"
import { type ComponentProps } from "react"
import { renderChildren } from "@/a2ui/render-children"

const columnVariants = cva("flex min-w-0 flex-col [&>*>button]:self-start", {
  variants: {
    align: {
      start: "items-start",
      center: "items-center",
      end: "items-end",
      stretch: "items-stretch",
    },
    justify: {
      start: "justify-start",
      center: "justify-center",
      end: "justify-end",
      spaceBetween: "justify-between",
      spaceAround: "justify-around",
      spaceEvenly: "justify-evenly",
    },
    spacing: {
      none: "gap-0",
      sm: "gap-2",
      md: "gap-4",
      lg: "gap-6",
    },
  },
  defaultVariants: {
    align: "stretch",
    justify: "start",
    spacing: "none",
  },
})

function Column({
  className,
  align,
  justify,
  spacing,
  ...props
}: ComponentProps<"div"> & VariantProps<typeof columnVariants>) {
  return (
    <div
      data-slot="column"
      className={cn(columnVariants({ align, justify, spacing, className }))}
      {...props}
    />
  )
}

export { Column, columnVariants }

const columnApi = {
  name: "Column",
  schema: spec(
    z
      .object({
        children: ChildListSchema.describe(
          "REF:#/$defs/ChildList|The child components rendered top to bottom, referenced by id.",
        ),
        align: z
          .enum(["start", "center", "end", "stretch"])
          .default("stretch")
          .describe(
            "Alignment of children along the cross axis (horizontally), like the CSS 'align-items' property.",
          )
          .optional(),
        justify: z
          .enum([
            "start",
            "center",
            "end",
            "spaceBetween",
            "spaceAround",
            "spaceEvenly",
          ])
          .default("start")
          .describe(
            "Arrangement of children along the main axis (vertically).",
          )
          .optional(),
        spacing: z
          .enum(["none", "sm", "md", "lg"])
          .default("none")
          .describe("Gap between children.")
          .optional(),
      })
      .strict(),
    { mixins: [] },
  ),
};

export const TalksifyColumn = createComponentImplementation(
  columnApi,
  ({ props, buildChild }) => {
    return (
      <Column
        align={props.align}
        justify={props.justify}
        spacing={props.spacing}
      >
        {renderChildren(props.children, buildChild)}
      </Column>
    );
  },
);

const twoColumnsApi = {
  name: "TwoColumns",
  schema: spec(
    z
      .object({
        start: ChildListSchema.describe(
          "REF:#/$defs/ChildList|The components of the left column, top to bottom.",
        ),
        end: ChildListSchema.describe(
          "REF:#/$defs/ChildList|The components of the right column, top to bottom.",
        ),
      })
      .strict(),
    { mixins: [] },
  ),
};

export const TalksifyTwoColumns = createComponentImplementation(
  twoColumnsApi,
  ({ props, buildChild }) => {
    return (
      <div className="grid gap-x-12 gap-y-8 [--gutter:0px] @xl:grid-cols-2">
        <Column spacing="md">{renderChildren(props.start, buildChild)}</Column>
        <Column spacing="md">{renderChildren(props.end, buildChild)}</Column>
      </div>
    );
  },
);
