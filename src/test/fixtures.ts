import type { DriveDto } from "../lib/types";

const GB = 1024 ** 3;

/** Drive sintetis untuk test: siap (hampir penuh), memeriksa, tidak tersedia, removable tanpa Recycle Bin. */
export const DRIVE_SIAP: DriveDto = {
  root: "C:\\",
  volume: "vol-C",
  status: "siap",
  label: "Lokal",
  kind: "Lokal",
  fs: "NTFS",
  total: 270 * GB,
  free: Math.round(27.2 * GB),
  recycle: { supported: true, size: Math.round(2.3 * GB), items: 41, max_bytes: 20 * GB, nuke_on_delete: false, query_failed: false },
};
export const DRIVE_MEMERIKSA: DriveDto = {
  root: "F:\\", volume: null, status: "memeriksa", label: null, kind: null, fs: null, total: null, free: null, recycle: null,
};
export const DRIVE_MATI: DriveDto = {
  root: "G:\\", volume: null, status: "tidak_tersedia", label: null, kind: null, fs: null, total: null, free: null, recycle: null,
};
export const DRIVE_TANPA_RECYCLE: DriveDto = {
  root: "E:\\",
  volume: "vol-E",
  status: "siap",
  label: "Cadangan",
  kind: "Removable",
  fs: "exFAT",
  total: 2048 * GB,
  free: 1200 * GB,
  recycle: { supported: false, size: 0, items: 0, max_bytes: null, nuke_on_delete: false, query_failed: false },
};
export const DRIVE_RECYCLE_GAGAL: DriveDto = {
  ...DRIVE_SIAP,
  root: "D:\\",
  label: "Data",
  recycle: { supported: true, size: 0, items: 0, max_bytes: 10 * GB, nuke_on_delete: false, query_failed: true },
};
