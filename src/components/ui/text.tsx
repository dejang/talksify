import { z } from "zod";
import {
  DynamicStringSchema,
  spec,
} from "@a2ui/web_core/v1_0";
import { createComponentImplementation } from "@a2ui/react"
import { cva, type VariantProps } from "class-variance-authority"
import { cn } from "cn"
import type { ComponentProps } from "react"

const textVariants = cva("fluid-text", {
  variants: {
    size: {
      xxs: "[--text-scale:0.625] [--text-leading:1.6]",
      xs: "[--text-scale:0.75] [--text-leading:1.333]",
      sm: "[--text-scale:0.875] [--text-leading:1.4286]",
      md: "[--text-scale:1] [--text-leading:1.5]",
      lg: "[--text-scale:1.125] [--text-leading:1.5556]",
      xl: "[--text-scale:1.25] [--text-leading:1.4]",
      xxl: "text-balance font-[380] tracking-[-0.012em] [--text-scale:1.75] [--text-leading:1.22]",
    },
    style: {
      normal: "",
      bold: "font-bold",
      italic: "italic",
      strikethrough: "line-through",
      underline: "underline",
      overline: "overline",
    },
    color: {
      default: "",
      muted: "text-muted-foreground",
      primary: "text-primary",
      secondary: "text-secondary-foreground",
      destructive: "text-destructive",
    },
    wrapMode: {
      none: "whitespace-nowrap",
      wrap: "whitespace-normal",
      breakWord: "break-words",
      breakAll: "break-all",
    },
    weight: {
      light: "font-light",
      normal: "font-normal",
      medium: "font-medium",
      semibold: "font-semibold",
      bold: "font-bold",
      black: "font-black",
    },
  },
  defaultVariants: {
    size: "md",
    style: "normal",
    color: "default",
    wrapMode: "wrap",
  },
})

function Text({
  className,
  size,
  style,
  color,
  wrapMode,
  weight,
  ...props
}: ComponentProps<"span"> & VariantProps<typeof textVariants>) {
  return (
    <span
      data-slot="text"
      className={cn(textVariants({ size, style, color, wrapMode, weight, className }))}
      {...props}
    />
  )
}

export { Text, textVariants }

const textApi = {
  name: "Text",
  schema: spec(
    z
      .object({
        text: DynamicStringSchema.describe(
          "REF:#/$defs/DynamicString|The text content to display.",
        ),
        size: z
          .enum(["xxs", "xs", "sm", "md", "lg", "xl", "xxl"])
          .default("md")
          .describe(
            "Font size of the text, scaling continuously with container width.",
          )
          .optional(),
        style: z
          .enum([
            "normal",
            "bold",
            "italic",
            "strikethrough",
            "underline",
            "overline",
          ])
          .default("normal")
          .describe("Text decoration style.")
          .optional(),
        color: z
          .enum([
            "default",
            "muted",
            "primary",
            "secondary",
            "destructive",
          ])
          .default("default")
          .describe("Semantic color of the text.")
          .optional(),
        wrapMode: z
          .enum(["none", "wrap", "breakWord", "breakAll"])
          .default("wrap")
          .describe(
            "How the text wraps. 'none' keeps it on a single line, 'wrap' wraps at word boundaries, 'breakWord' breaks long words, 'breakAll' breaks at any character.",
          )
          .optional(),
        weight: z
          .enum([
            "light",
            "normal",
            "medium",
            "semibold",
            "bold",
            "black",
          ])
          .describe("Font weight, from lightest to boldest.")
          .optional(),
      })
      .strict(),
    { mixins: [] },
  ),
};

export const TalksifyText = createComponentImplementation(
  textApi,
  ({ props, accessibilityRef }) => {
    return (
      <Text
        ref={accessibilityRef}
        size={props.size}
        style={props.style}
        color={props.color}
        wrapMode={props.wrapMode}
        weight={props.weight}
      >
        {props.text}
      </Text>
    );
  },
);
