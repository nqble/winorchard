/** The top of an app's page: its icon, name and publisher. The same on Updates, Installed and Discover. */
import type { Package } from '../api/client';
import { AppIcon } from './AppIcon';

export function AppHeader({ pkg, icon, publisher }: { pkg: Package; icon?: string; publisher?: string | null }) {
  return (
    <header class="flex items-center gap-4">
      <AppIcon name={pkg.name} id={pkg.id} size={64} icon={icon} />
      <div class="min-w-0">
        <h1 class="truncate text-[28px] leading-9 font-semibold">{pkg.name}</h1>
        {publisher && <p class="truncate text-muted">{publisher}</p>}
      </div>
    </header>
  );
}
