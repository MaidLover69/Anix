import React from 'react';
import { Button } from './ui/Button';
import { Modal } from './ui/Modal';
import { t } from '../i18n';

export interface VerifyLinkTarget {
  /** Extension id from the link; the backend checks it again when Open is pressed. */
  id: string;
  name: string;
}

interface Props {
  target: VerifyLinkTarget | null;
  onOpen: (target: VerifyLinkTarget) => void;
  onCancel: () => void;
}

/**
 * An anix://verify/<id> link only asks: nothing is searched or opened until the user presses Open
 * (that press is the user asking for the check).
 */
export const VerifyLinkDialog: React.FC<Props> = ({ target, onOpen, onCancel }) => (
  <Modal
    isOpen={target !== null}
    onClose={onCancel}
    title={t('verifyLink.title', { name: target?.name ?? '' })}
    size="md"
    footer={
      <>
        <Button variant="ghost" onClick={onCancel}>
          {t('common.cancel')}
        </Button>
        <Button variant="primary" onClick={() => target && onOpen(target)}>
          {t('verifyLink.open')}
        </Button>
      </>
    }
  >
    <p className="text-[13px] text-text-secondary">{t('verifyLink.body')}</p>
  </Modal>
);
