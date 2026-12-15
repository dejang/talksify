import { useMemo } from "react"
import { cn } from "cn"
import { z } from "zod"
import { ChildListSchema, DynamicNumberSchema, spec } from "@a2ui/web_core/v1_0"
import { createComponentImplementation } from "@a2ui/react"
import { renderChildren } from "@/a2ui/render-children"

function AspectRatio({
  ratio,
  className,
  ...props
}: React.ComponentProps<"div"> & { ratio: number }) {
  const style = useMemo(
    () => ({ "--ratio": ratio }) as React.CSSProperties,
    [ratio],
  )
  return (
    <div
      data-slot="aspect-ratio"
      style={style}
      className={cn("relative aspect-(--ratio)", className)}
      {...props}
    />
  )
}

export { AspectRatio }

const aspectRatioApi = {
  name: "AspectRatio",
  schema: spec(
    z
      .object({
        ratio: DynamicNumberSchema.describe(
          "REF:#/$defs/DynamicNumber|Width divided by height, e.g. 1 for a square, 1.777 for 16:9.",
        ),
        children: ChildListSchema.describe(
          "REF:#/$defs/ChildList|The content filling the framed area, e.g. an image or video component.",
        ),
      })
      .strict(),
    { mixins: [] },
  ),
};

export const TalksifyAspectRatio = createComponentImplementation(
  aspectRatioApi,
  ({ props, buildChild }) => {
    return (
      <AspectRatio ratio={props.ratio}>
        {renderChildren(props.children, buildChild)}
      </AspectRatio>
    );
  },
);
