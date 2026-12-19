import type { VerificationStatus } from "@/lib/api";
import { STATUS_INFO } from "@/lib/format";

export function StatusBadge({ status, compact = false }: { status: VerificationStatus; compact?: boolean }) {
  const info = STATUS_INFO[status];
  return (
    <span
      title={info.description}
      className={`inline-flex items-center gap-1 rounded-full px-2 py-0.5 text-[11px] font-medium ring-1 ring-inset ${info.tone}`}
    >
      <span aria-hidden className="h-1.5 w-1.5 rounded-full bg-current opacity-70" />
      {compact && status === "source" ? "Nettside" : info.label}
    </span>
  );
}
