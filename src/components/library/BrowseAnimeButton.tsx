import React from 'react';
import { Compass } from 'lucide-react';
import { useNavigate } from 'react-router';
import { Button } from '../ui/Button';
import { t } from '../../i18n';

/** The next step on an empty library screen: go and find something. */
export const BrowseAnimeButton: React.FC = () => {
  const navigate = useNavigate();
  return (
    <Button variant="primary" onClick={() => navigate('/discover')}>
      <Compass aria-hidden="true" className="h-4 w-4" />
      {t('watchlistTab.browseAnime')}
    </Button>
  );
};
