import React from 'react';
import { Modal } from '../ui/Modal';
import { Button } from '../ui/Button';
import { t } from '../../i18n';

interface StillWatchingDialogProps {
  isOpen: boolean;
  /** What Continue starts, e.g. "Episode 5". */
  label: string;
  onContinue: () => void;
  onStop: () => void;
  container: HTMLElement | null;
}

/** Asked at an episode boundary after several auto-advances with no input; Esc is Stop. */
export const StillWatchingDialog: React.FC<StillWatchingDialogProps> = ({ isOpen, label, onContinue, onStop, container }) => (
  <Modal
    isOpen={isOpen}
    onClose={onStop}
    title={t('playerEnd.stillWatching')}
    size="sm"
    container={container}
    footer={
      <>
        <Button variant="ghost" onClick={onStop}>
          {t('playerEnd.stop')}
        </Button>
        <Button variant="primary" onClick={onContinue} data-autofocus>
          {t('playerEnd.continueWith', { label })}
        </Button>
      </>
    }
  >
    <p className="text-[13px] text-text-secondary">{t('playerEnd.stillWatchingBody')}</p>
  </Modal>
);
