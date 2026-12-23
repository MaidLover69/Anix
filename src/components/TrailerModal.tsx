import React, { useEffect, useRef } from 'react';
import { listen } from '@tauri-apps/api/event';
import { Modal } from './ui/Modal';
import type { Trailer } from '../types';
import { t } from '../i18n';

interface TrailerModalProps {
  isOpen: boolean;
  onClose: () => void;
  trailer?: Trailer | null;
  animeTitle: string;
}

/** True when the trailer can be embedded (only YouTube is supported). */
export function isPlayableTrailer(trailer?: Trailer | null): boolean {
  return !!trailer?.id && trailer.site?.toLowerCase() === 'youtube';
}

export const TrailerModal: React.FC<TrailerModalProps> = ({
  isOpen,
  onClose,
  trailer,
  animeTitle,
}) => {
  // The trailer is a cross-origin frame the page cannot pause, so it closes when hidden to the tray.
  const closeRef = useRef(onClose);
  closeRef.current = onClose;
  useEffect(() => {
    if (!isOpen) return;
    let unlisten: (() => void) | null = null;
    let disposed = false;
    listen('main-window-hidden', () => closeRef.current()).then((fn) => {
      if (disposed) fn();
      else unlisten = fn;
    });
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, [isOpen]);

  if (!trailer || !isPlayableTrailer(trailer)) return null;

  const embedUrl = `https://www.youtube-nocookie.com/embed/${trailer.id}?autoplay=1&rel=0`;

  return (
    <Modal isOpen={isOpen} onClose={onClose} title={t('trailerModal.title', { title: animeTitle })} size="2xl">
      <div className="aspect-video w-full overflow-hidden rounded-xl bg-black">
        <iframe
          src={embedUrl}
          title={t('trailerModal.title', { title: animeTitle })}
          allow="accelerometer; autoplay; clipboard-write; encrypted-media; gyroscope; picture-in-picture"
          allowFullScreen
          className="h-full w-full border-0"
        />
      </div>
    </Modal>
  );
};
