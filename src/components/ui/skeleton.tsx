import { cn } from "cn"
import { z } from "zod"
import { spec } from "@a2ui/web_core/v1_0"
import { createComponentImplementation } from "@a2ui/react"

function Skeleton({ className, ...props }: React.ComponentProps<"div">) {
  return (
    <div
      data-slot="skeleton"
      className={cn("animate-pulse rounded-md bg-muted", className)}
      {...props}
    />
  )
}

export { Skeleton }

const skeletonApi = {
  name: "Skeleton",
  schema: spec(z.object({}).strict(), { mixins: [] }),
};

export const TalksifySkeleton = createComponentImplementation(
  skeletonApi,
  ({ accessibilityRef }) => {
    return <Skeleton ref={accessibilityRef} className="h-4 w-full" />;
  },
);
