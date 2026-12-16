/** Menggabungkan nama kelas, melewati nilai kosong. */
export const cx = (...kelas: (string | false | null | undefined)[]): string => kelas.filter(Boolean).join(" ");
