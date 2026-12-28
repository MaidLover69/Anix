import React, { useId, useState } from 'react';
import { Button, Modal, Switch } from '../ui';
import { formatBytes } from '../library/format';
import { t } from '../../i18n';
import type { DownloadRecord } from '../../types';

/** The one confirmation for deleting a selection of saved episodes. */
export const BatchDeleteDialog: React.FC<{
  records: DownloadRecord[];
  onClose: () => void;
  onConfirm: (deleteFiles: boolean) => void;
}> = ({ records, onClose, onConfirm }) => {
  const [deleteFiles, setDeleteFiles] = useState(true);
  const label = useId();
  const size = formatBytes(records.reduce((sum, r) => sum + (r.file_size ?? 0), 0));
  return (
    <Modal
      isOpen
      onClose={onClose}
      title={t('downloads.removeSelectedTitle')}
      size="md"
      footer={
        <>
          <Button variant="ghost" onClick={onClose}>
            {t('common.cancel')}
          </Button>
          <Button variant="danger" onClick={() => onConfirm(deleteFiles)}>
            {deleteFiles ? t('common.delete') : t('common.remove')}
          </Button>
        </>
      }
    >
      <div className="flex flex-col gap-3 text-sm text-text-secondary">
        <p>
          {t('downloads.selectedWillBeRemoved', { count: records.length })}
          {size ? ` (${size})` : ''}
        </p>
        <label className="flex items-center justify-between gap-3 text-text-primary">
          <span id={label}>{t('downloads.deleteFilesToo')}</span>
          <Switch aria-labelledby={label} checked={deleteFiles} onChange={setDeleteFiles} />
        </label>
        {deleteFiles && <p className="text-xs font-medium text-state-error">{t('downloads.cannotBeUndone')}</p>}
      </div>
    </Modal>
  );
};
