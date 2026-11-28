import { useEffect, useState } from 'react';
import { useMutation, useQuery } from '@tanstack/react-query';
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import type { DesktopStatus, FastDrawingStatus, HardwareReport, OfflineStatus } from '../types';

/** Fast drawing on NVIDIA; changes only with a restart, so it is read once. */
export function useFastDrawingStatus() {
  return useQuery<FastDrawingStatus>({
    queryKey: ['fastDrawing'],
    queryFn: () => invoke<FastDrawingStatus>('fast_drawing_status'),
    staleTime: Infinity,
    retry: false,
  });
}

const ONLINE: OfflineStatus = { offline: false, saved_at: null, fallback: null };

/** Whether saved data, or another catalogue than AniList, is being shown; follows `offline-status`. */
export function useOfflineStatus(): OfflineStatus {
  const [status, setStatus] = useState<OfflineStatus>(ONLINE);

  useEffect(() => {
    let cancelled = false;
    let unlisten: (() => void) | undefined;

    listen<OfflineStatus>('offline-status', (event) => setStatus(event.payload ?? ONLINE))
      .then((stop) => {
        if (cancelled) stop();
        else unlisten = stop;
      })
      .catch((err) => console.debug('[Offline] listen failed (not running in Tauri?):', err));
    invoke<OfflineStatus>('get_offline_status')
      .then((initial) => {
        if (!cancelled) setStatus(initial);
      })
      .catch(() => {});

    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, []);

  return status;
}

export const DESKTOP_STATUS_KEY = ['desktopStatus'] as const;

/** Tray and autostart state. */
export function useDesktopStatus() {
  return useQuery<DesktopStatus>({
    queryKey: DESKTOP_STATUS_KEY,
    queryFn: () => invoke<DesktopStatus>('get_desktop_status'),
    staleTime: 0,
    retry: false,
  });
}

/** Whether the disk holding Anix's data is full; checked every minute. */
export function useDataDiskLow(): boolean {
  const { data } = useQuery<boolean>({
    queryKey: ['dataDiskLow'],
    queryFn: () => invoke<boolean>('data_disk_low'),
    refetchInterval: 60_000,
    retry: false,
  });
  return data === true;
}

/** The hardware-acceleration check. It runs `vainfo`, so only when asked for. */
export function useHardwareReport(enabled: boolean) {
  return useQuery<HardwareReport>({
    queryKey: ['hardwareReport'],
    queryFn: () => invoke<HardwareReport>('get_hardware_report'),
    enabled,
    staleTime: Infinity,
    retry: false,
  });
}

/** Settings › System › Save report: asks where to save and returns the path, or null when cancelled. */
export function useSaveDiagnosticsReport() {
  return useMutation({ mutationFn: () => invoke<string | null>('save_diagnostics_report') });
}

/** Opens the folder with the log file in the file manager. */
export function useOpenLogFolder() {
  return useMutation({ mutationFn: () => invoke<void>('open_log_folder') });
}

/** Font families installed on the system; empty when the list cannot be read. */
export function useSystemFonts() {
  return useQuery<string[]>({
    queryKey: ['systemFonts'],
    queryFn: () => invoke<string[]>('list_system_fonts'),
    staleTime: Infinity,
    retry: false,
  });
}
