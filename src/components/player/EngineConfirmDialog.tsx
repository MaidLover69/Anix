import React, { useCallback, useEffect, useRef, useState } from 'react';
import { isAppRoute, routeHandledBySession, takeStartRoute } from '../../lib/startRoute';
import { useLocation, useNavigate } from 'react-router-dom';
import { useQueryClient } from '@tanstack/react-query';
import { invoke } from '@tauri-apps/api/core';
import { Button } from '../ui/Button';
import { Modal } from '../ui/Modal';
import { MPV_STATUS_KEY, useEmbeddedMpvStatus } from '../../hooks/useEmbeddedMpvStatus';
import { t } from '../../i18n';
import { useHighModule } from '../meme/Meme';

/** Seconds the question waits before Anix assumes the window is blank and switches back. */
export const CONFIRM_SECONDS = 15;

export type Answer = 'keep' | 'switch_back' | 'no_answer';

/**
 * Seconds left of a Keep / Switch back question, counted only while the user is looking: shown
 * and focused (not on another workspace, behind other windows or hidden to the tray), like the
 * backend's own deadline. Calls `onTimeout` once it reaches zero.
 */
export function useConfirmCountdown(open: boolean, onTimeout: () => void): number {
  const [left, setLeft] = useState(CONFIRM_SECONDS);
  useEffect(() => {
    if (!open) return;
    const timer = window.setInterval(() => {
      if (document.visibilityState === 'visible' && document.hasFocus()) setLeft((s) => Math.max(0, s - 1));
    }, 1000);
    return () => window.clearInterval(timer);
  }, [open]);
  useEffect(() => {
    if (open && left === 0) onTimeout();
  }, [open, left, onTimeout]);
  return left;
}

/**
 * After a switch to embedded mpv (or an update of libmpv or WebKit), asks whether the window
 * shows correctly. A blank window cannot be detected from the page, so no answer in time goes
 * back to the web player and restarts on the same screen. Also reopens that screen after a
 * restart Anix asked for.
 */
export const EngineConfirmDialog: React.FC = () => {
  const status = useEmbeddedMpvStatus().data;
  const queryClient = useQueryClient();
  const navigate = useNavigate();
  const location = useLocation();
  const routeRef = useRef('');
  routeRef.current = `${location.pathname}${location.search}`;
  const [answered, setAnswered] = useState(false);
  const open = status?.ask_confirm === true && !answered;

  useEffect(() => {
    void takeStartRoute().then(async (route) => {
      // With "Last session" the restore opens it in a tab of its own, after the saved tabs are back.
      if (isAppRoute(route) && !(await routeHandledBySession())) navigate(route, { replace: true });
    });
  }, [navigate]);

  const answer = useCallback(
    (kind: Answer) => {
      setAnswered(true);
      invoke('embedded_mpv_answer', { answer: kind, route: routeRef.current })
        .catch((e) => console.warn('embedded mpv answer:', e))
        .finally(() => queryClient.invalidateQueries({ queryKey: MPV_STATUS_KEY }));
    },
    [queryClient]
  );

  const timeout = useCallback(() => answer('no_answer'), [answer]);
  const left = useConfirmCountdown(open, timeout);

  const high = useHighModule();
  return (
    <Modal
      isOpen={open}
      // Whoever can close this dialog can see the window.
      onClose={() => answer('keep')}
      title={t('engineConfirmDialog.title')}
      header={
        high && (
          // High: a caption above the plain title (CSS); the countdown below says the same in plain words.
          <p aria-hidden="true" className="meme-cf-cap">
            {high.memeLine('keepPlayer').replace(/[\s—]+$/, '')}
          </p>
        )
      }
      size="md"
      footer={
        <>
          <Button variant="ghost" onClick={() => answer('switch_back')}>
            {t('engineConfirmDialog.switchBack')}
          </Button>
          <Button variant="primary" onClick={() => answer('keep')}>
            {t('engineConfirmDialog.keep')}
          </Button>
        </>
      }
    >
      <p className="text-[13px] text-text-secondary">
        {t('engineConfirmDialog.body')}
      </p>
      <p className="mt-3 text-[13px] font-medium tabular-nums text-text-primary">
        {t('engineConfirmDialog.switchingBackIn', { count: left })}
      </p>
    </Modal>
  );
};
