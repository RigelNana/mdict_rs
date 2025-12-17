import { Outlet } from 'react-router-dom';
import { Sidebar } from './Sidebar';
import { Header } from './Header';
import { useAppStore } from '@/stores/appStore';
import { cn } from '@/lib/utils';

export function Layout() {
  const { sidebarOpen } = useAppStore();

  return (
    <div className="min-h-screen flex flex-col">
      <Header />
      <div className="flex flex-1 overflow-hidden">
        <Sidebar />
        <main
          className={cn(
            "flex-1 overflow-auto p-4 transition-all duration-300",
            sidebarOpen ? "ml-0 md:ml-72" : "ml-0"
          )}
        >
          <Outlet />
        </main>
      </div>
    </div>
  );
}
