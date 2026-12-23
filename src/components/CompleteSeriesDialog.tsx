import React, { useState } from 'react';
import { Button } from './ui/Button';
import { Modal } from './ui/Modal';
import { Spinner } from './ui/Spinner';
import { errorMessage } from './ui/ErrorState';
import { CustomSelect } from './CustomSelect';
import { mediaFormatLabel } from './library/format';
import type { PosterMenuTarget } from './PosterContextMenu';
import { useFranchiseOrder } from '../hooks/useFranchise';
import { LIST_STATUS_OPTIONS, useSetListStatus } from '../hooks/useLibrary';
import { seriesMembers } from '../lib/series';
import type { OrderDetails, OrderNode } from '../lib/watchOrder';
import { useUIStore } from '../stores/uiStore';
import type { AnimeDetails, ListStatusValue } from '../types';
import { t } from '../i18n';

interface CompleteSeriesDialogProps {
  details: AnimeDetails;
  /** This anime, as the page's status control files it. */
  target: PosterMenuTarget;
  onClose: () => void;
}

/** Which entries of the series to file, and under what. Mount it to open it. */
export const CompleteSeriesDialog: React.FC<CompleteSeriesDialogProps> = ({ details, target, onClose }) => {
  // A side story or special is not on the watch order; its parent's order has the seasons.
  const parent = details.relations?.edges.find((e) => e.relationType === 'PARENT' && e.node)?.node;
  const root = parent ? null : (details as OrderDetails);
  const { entries, known, loading } = useFranchiseOrder(parent?.id ?? details.id, root);
  // The page's own anime is always first, even while the parent's order loads or if it fails.
  const members = [
    details as OrderNode,
    ...seriesMembers(
      entries.map((e) => e.node),
      new Map([...known, [details.id, details as OrderDetails]])
    ).filter((node) => node.id !== details.id),
  ];

  const setStatus = useSetListStatus();
  const showToast = useUIStore((s) => s.showToast);
  // Only what the user changed; the rest follows the defaults as entries arrive.
  const [checked, setChecked] = useState<Record<number, boolean>>({});
  const [chosen, setChosen] = useState<Record<number, ListStatusValue>>({});
  const [saving, setSaving] = useState(false);

  // An entry that has not aired cannot have been completed, so it starts left out.
  const included = (node: OrderNode) => checked[node.id] ?? (node.id === details.id || node.status !== 'NOT_YET_RELEASED');
  const titleOf = (node: OrderNode) =>
    node.id === target.id
      ? target.title
      : node.title?.english || node.title?.userPreferred || node.title?.romaji || t('watchOrder.untitled');

  const save = async (nodes: OrderNode[]) => {
    setSaving(true);
    try {
      for (const node of nodes) {
        const own = node.id === target.id;
        await setStatus.mutateAsync({
          anilistId: node.id,
          title: titleOf(node),
          cover: own ? target.cover : node.coverImage?.extraLarge || node.coverImage?.large,
          format: own ? target.format : node.format,
          averageScore: own ? target.averageScore : null,
          status: chosen[node.id] ?? 'COMPLETED',
        });
      }
      onClose();
    } catch (err) {
      showToast({ type: 'error', title: t('detailStickyBar.couldNotUpdateList'), message: errorMessage(err) });
      setSaving(false);
    }
  };

  const self = [details as OrderNode];

  return (
    <Modal
      isOpen
      onClose={() => !saving && onClose()}
      title={t('completeSeries.title')}
      footer={
        <>
          <Button variant="ghost" onClick={onClose} disabled={saving}>
            {t('common.cancel')}
          </Button>
          <Button variant="neutral" onClick={() => save(self)} disabled={saving}>
            {t('completeSeries.onlyThis')}
          </Button>
          <Button variant="primary" data-autofocus onClick={() => save(members.filter(included))} disabled={saving || loading || !members.some(included)}>
            {saving ? t('editListEntryModal.saving') : t('common.save')}
          </Button>
        </>
      }
    >
      {loading && <Spinner size="sm" label={t('watchOrder.findingMore')} className="mb-2 text-text-muted" />}
      <ul className="flex max-h-[50vh] flex-col gap-2 overflow-y-auto p-1">
        {members.map((node) => (
          <li key={node.id} className="flex items-center gap-3">
            <label className="flex min-w-0 flex-1 cursor-pointer items-center gap-2.5">
              <input
                type="checkbox"
                className="h-4 w-4 flex-shrink-0 accent-accent-600"
                checked={included(node)}
                disabled={saving}
                onChange={(e) => setChecked((prev) => ({ ...prev, [node.id]: e.target.checked }))}
              />
              <span className="flex min-w-0 flex-col">
                <span className="text-[13px] font-medium leading-[18px] text-text-primary line-clamp-2">{titleOf(node)}</span>
                <span className="text-xs text-text-muted">
                  {[mediaFormatLabel(node.format ?? null), node.seasonYear].filter(Boolean).join(' · ')}
                </span>
              </span>
            </label>
            <CustomSelect
              aria-label={t('completeSeries.statusOf', { title: titleOf(node) })}
              className="w-40 flex-shrink-0"
              size="sm"
              value={chosen[node.id] ?? 'COMPLETED'}
              onChange={(value) => setChosen((prev) => ({ ...prev, [node.id]: value as ListStatusValue }))}
              options={LIST_STATUS_OPTIONS}
              disabled={saving || !included(node)}
            />
          </li>
        ))}
      </ul>
    </Modal>
  );
};
