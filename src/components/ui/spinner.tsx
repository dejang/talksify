import { cn } from "cn"
import { Loader2Icon } from "lucide-react"
import { z } from "zod"
import { spec } from "@a2ui/web_core/v1_0"
import { createComponentImplementation } from "@a2ui/react"

function Spinner({ className, ...props }: React.ComponentProps<"svg">) {
  return (
    <Loader2Icon data-slot="spinner" role="status" aria-label="Loading" className={cn("size-4 animate-spin", className)} {...props} />
  )
}

export { Spinner }

const spinnerApi = {
  name: "Spinner",
  schema: spec(z.object({}).strict(), { mixins: [] }),
};

export const TalksifySpinner = createComponentImplementation(
  spinnerApi,
  ({ accessibilityRef }) => {
    return <Spinner ref={accessibilityRef} />;
  },
);
