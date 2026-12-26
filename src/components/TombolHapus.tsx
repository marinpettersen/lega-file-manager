/** Tombol hapus di bilah bawah: garis merah, merah penuh hanya di dalam dialog (R-29). */
import { Trash2 } from "lucide-react";
import { Button } from "./Button";

export function TombolHapus({ alasan, onHapus }: { /** Ada = tombol mati, dengan sebabnya. */ alasan: string | null; onHapus: () => void }) {
  return (
    <Button kind="dangerOutline" icon={Trash2} keycap="Del" disabled={alasan !== null} title={alasan ?? undefined} aria-description={alasan ?? undefined} onClick={onHapus}>
      Hapus
    </Button>
  );
}
