import { Outlet } from 'react-router-dom';
import { Sidebar } from './Sidebar';
import { Header } from './Header';
import { useAppStore } from '@/stores/appStore';
import { cn } from '@/lib/utils';

// 侧边栏宽度 - 与 Sidebar 保持一致
const SIDEBAR_WIDTH = 288; // 18rem = 288px

export function Layout() {
  const { sidebarOpen, setSidebarOpen } = useAppStore();

  return (
    <div className="h-dvh flex flex-col overflow-hidden bg-background">
      <Header />
      
      <div className="flex-1 flex overflow-hidden relative">
        {/* 侧边栏 */}
        <Sidebar />
        
        {/* 主内容区 */}
        <main
          className={cn(
            "flex-1 overflow-auto",
            "transition-[margin] duration-300 ease-in-out",
            // 桌面端：侧边栏打开时留出空间
            sidebarOpen && "sm:ml-72"
          )}
        >
          <div className="p-4 min-h-full max-w-5xl mx-auto">
            <Outlet />
          </div>
        </main>
        
        {/* 移动端遮罩层 */}
        <div
          className={cn(
            "fixed inset-0 z-30 bg-black/50",
            "transition-opacity duration-300",
            // 只在移动端且侧边栏打开时显示
            sidebarOpen ? "opacity-100 sm:opacity-0 sm:pointer-events-none" : "opacity-0 pointer-events-none"
          )}
          onClick={() => setSidebarOpen(false)}
          aria-hidden="true"
        />
      </div>
    </div>
  );
}
