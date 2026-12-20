import React, { useState } from 'react';
import { RotateCcw } from 'lucide-react';
import { useQueryClient } from '@tanstack/react-query';
import { Button } from '../ui/Button';
import { Modal } from '../ui/Modal';
import { errorMessage } from '../ui/ErrorState';
import { DEFAULT_SETTINGS, useSaveSettings } from '../../hooks/useSettings';
import { resetChanges } from '../../lib/settingsReset';
import { invalidateCatalogueQueries } from '../../hooks/useAniList';
import { useUIStore } from '../../stores/uiStore';
import type { AppSettings } from '../../types';
import { t } from '../../i18n';

/** "Reset this section" at the foot of a Settings section; null for sections that own no resettable settings. */
export const ResetSection: React.FC<{ id: string; title: string }> = ({ id, title }) => {
  const [open, setOpen] = useState(false);
  const save = useSaveSettings();
  const queryClient = useQueryClient();
  const showToast = useUIStore((s) => s.showToast);
  const changes = resetChanges(id, DEFAULT_SETTINGS as unknown as Record<string, unknown>);
  if (!changes) return null;

  const reset = () =>
    save.mutate(changes as Partial<AppSettings>, {
      onSuccess: () => {
        setOpen(false);
        if (id === 'network') invalidateCatalogueQueries(queryClient);
        showToast({ type: 'success', title: t('settingsReset.done', { section: title }) });
      },
      onError: (err) => showToast({ type: 'error', title: t('common.couldNotSaveSettings'), message: errorMessage(err) }),
    });

  return (
    <div className="flex justify-end pt-2">
      <Button variant="ghost" size="sm" onClick={() => setOpen(true)}>
        <RotateCcw aria-hidden="true" className="h-3.5 w-3.5" />
        {t('settingsReset.button')}
      </Button>
      <Modal
        isOpen={open}
        onClose={() => setOpen(false)}
        title={t('settingsReset.title', { section: title })}
        size="sm"
        footer={
          <>
            <Button variant="secondary" onClick={() => setOpen(false)}>{t('common.cancel')}</Button>
            <Button variant="danger" onClick={reset} disabled={save.isPending}>{t('settingsReset.confirm')}</Button>
          </>
        }
      >
        <p className="text-[13px] leading-5 text-text-secondary">{t('settingsReset.body')}</p>
      </Modal>
    </div>
  );
};
