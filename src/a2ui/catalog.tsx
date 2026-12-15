import { type ReactCatalogComponent } from "@a2ui/react";
import { Catalog } from "@a2ui/web_core/v1_0";
import { TalksifyAccordion, TalksifyAccordionItem } from "@/components/ui/accordion";
import { TalksifyAlertDialog } from "@/components/ui/alert-dialog";
import { TalksifyAlert } from "@/components/ui/alert";
import { TalksifyAspectRatio } from "@/components/ui/aspect-ratio";
import { TalksifyAvatar } from "@/components/ui/avatar";
import { TalksifyBadge } from "@/components/ui/badge";
import { TalksifyBreadcrumb } from "@/components/ui/breadcrumb";
import { TalksifyButton } from "@/components/ui/button";
import { TalksifyButtonGroup } from "@/components/ui/button-group";
import { TalksifyCalendar } from "@/components/ui/calendar";
import { TalksifyCarousel } from "@/components/ui/carousel";
import { TalksifyChart } from "@/components/ui/chart";
import { TalksifyCodeBlock } from "@/components/ui/code-block";
import { TalksifyCombobox } from "@/components/ui/combobox";
import { TalksifyDatePicker } from "@/components/ui/date-picker";
import { TalksifyDropdownMenu } from "@/components/ui/dropdown-menu";
import { TalksifyEmpty } from "@/components/ui/empty";
import { TalksifyImage } from "@/components/ui/image";
import { TalksifyItem } from "@/components/ui/item";
import { TalksifyPagination } from "@/components/ui/pagination";
import { TalksifyPopover } from "@/components/ui/popover";
import { TalksifySidebar } from "@/components/ui/sidebar";
import { TalksifyTable } from "@/components/ui/table";
import { TalksifyToggleGroup } from "@/components/ui/toggle-group";
import { TalksifyCard } from "@/components/ui/card";
import { TalksifyCheckbox } from "@/components/ui/checkbox";
import { TalksifyColumn, TalksifyTwoColumns } from "@/components/ui/column";
import { TalksifyCollapsible } from "@/components/ui/collapsible";
import { TalksifyDialog } from "@/components/ui/dialog";
import { TalksifyDrawer } from "@/components/ui/drawer";
import { TalksifyHoverCard } from "@/components/ui/hover-card";
import { TalksifyInput } from "@/components/ui/input";
import { TalksifyProgress } from "@/components/ui/progress";
import { TalksifyRadioGroup } from "@/components/ui/radio-group";
import { TalksifyScrollArea } from "@/components/ui/scroll-area";
import { TalksifySelect } from "@/components/ui/select";
import { TalksifySeparator } from "@/components/ui/separator";
import { TalksifySheet } from "@/components/ui/sheet";
import { TalksifySkeleton } from "@/components/ui/skeleton";
import { TalksifySlider } from "@/components/ui/slider";
import { TalksifySpinner } from "@/components/ui/spinner";
import { TalksifySwitch } from "@/components/ui/switch";
import { TalksifyTabs } from "@/components/ui/tabs";
import { TalksifyTextarea } from "@/components/ui/textarea";
import { TalksifyText } from "@/components/ui/text";
import { TalksifyTooltip } from "@/components/ui/tooltip";

export const talksifyCatalogId = "https://talksify.app/a2ui/v1_0/catalog.json";

export const talksifyCatalog = new Catalog<ReactCatalogComponent>(
  talksifyCatalogId,
  "1.0",
  [
    TalksifyAccordion,
    TalksifyAccordionItem,
    TalksifyAlertDialog,
    TalksifyAlert,
    TalksifyAspectRatio,
    TalksifyAvatar,
    TalksifyBadge,
    TalksifyBreadcrumb,
    TalksifyButton,
    TalksifyButtonGroup,
    TalksifyCalendar,
    TalksifyCarousel,
    TalksifyChart,
    TalksifyCodeBlock,
    TalksifyCombobox,
    TalksifyDatePicker,
    TalksifyDropdownMenu,
    TalksifyEmpty,
    TalksifyImage,
    TalksifyItem,
    TalksifyPagination,
    TalksifyPopover,
    TalksifySidebar,
    TalksifyTable,
    TalksifyToggleGroup,
    TalksifyCard,
    TalksifyCheckbox,
    TalksifyColumn,
    TalksifyTwoColumns,
    TalksifyCollapsible,
    TalksifyDialog,
    TalksifyDrawer,
    TalksifyHoverCard,
    TalksifyInput,
    TalksifyProgress,
    TalksifyRadioGroup,
    TalksifyScrollArea,
    TalksifySelect,
    TalksifySeparator,
    TalksifySheet,
    TalksifySkeleton,
    TalksifySlider,
    TalksifySpinner,
    TalksifySwitch,
    TalksifyTabs,
    TalksifyTextarea,
    TalksifyText,
    TalksifyTooltip,
  ],
  [],
  {
    schemaUri: "https://json-schema.org/draft/2020-12/schema",
    schemaId: talksifyCatalogId,
    title: "Talksify A2UI Catalog",
    description: "Standalone A2UI 1.0 component catalog for Talksify.",
  },
);
