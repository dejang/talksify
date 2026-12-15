import { cva, type VariantProps } from "class-variance-authority"
import { cn } from "cn"
import { z } from "zod"
import { DynamicStringSchema, spec } from "@a2ui/web_core/v1_0"
import { createComponentImplementation } from "@a2ui/react"

const imageVariants = cva("block w-full h-full", {
  variants: {
    fit: {
      cover: "object-cover",
      contain: "object-contain",
      fill: "object-fill",
      none: "object-none",
      "scale-down": "object-scale-down",
    },
    rounded: {
      none: "rounded-none",
      sm: "rounded-sm",
      md: "rounded-md",
      lg: "rounded-lg",
      full: "rounded-full",
    },
  },
  defaultVariants: {
    fit: "cover",
    rounded: "md",
  },
})

function Image({
  className,
  fit,
  rounded,
  alt,
  ...props
}: React.ComponentProps<"img"> & VariantProps<typeof imageVariants>) {
  return (
    <img
      data-slot="image"
      alt={alt}
      className={cn(imageVariants({ fit, rounded }), className)}
      {...props}
    />
  )
}

export { Image }

const imageApi = {
  name: "Image",
  schema: spec(
    z
      .object({
        src: DynamicStringSchema.describe(
          "REF:#/$defs/DynamicString|Image URL or data URI.",
        ),
        alt: DynamicStringSchema.describe(
          "REF:#/$defs/DynamicString|Alternative text describing the image.",
        ),
        fit: z
          .enum(["cover", "contain", "fill", "none", "scale-down"])
          .describe("How the image fits its container.")
          .optional(),
        rounded: z
          .enum(["none", "sm", "md", "lg", "full"])
          .describe("Border radius of the image.")
          .optional(),
      })
      .strict(),
    { mixins: [] },
  ),
};

export const TalksifyImage = createComponentImplementation(
  imageApi,
  ({ props }) => {
    return (
      <Image
        src={props.src}
        alt={props.alt}
        fit={props.fit}
        rounded={props.rounded}
      />
    );
  },
);
