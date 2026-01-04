import { memo } from 'react';
import { Link } from 'react-router-dom';
import { Download, Trash2 } from 'lucide-react';
import { Button } from '@/components/ui/button';
import { Checkbox } from '@/components/ui/checkbox';
import { ScrollArea } from '@/components/ui/scroll-area';
import { Separator } from '@/components/ui/separator';
import { useAppStore } from '@/stores/appStore';
import { useDictionaries } from '@/hooks/useDictionaries';
import { useHistory, useClearHistory } from '@/hooks/useHistory';
import { api } from '@/api/client';
import { cn } from '@/lib/utils';

// 侧边栏宽度常量 - 用于保持一致性
const SIDEBAR_WIDTH = 288; // 18rem = 288px

export const Sidebar = memo(function Sidebar() {
  const { sidebarOpen, enabledDicts, setDictEnabled, setSidebarOpen } = useAppStore();
  const { data: dictionaries = [] } = useDictionaries();
  const { data: history = [] } = useHistory(100);
  const clearHistory = useClearHistory();

  // 点击历史记录项时，在移动端自动关闭侧边栏
  const handleHistoryClick = () => {
    if (window.innerWidth < 768) {
      setSidebarOpen(false);
    }
  };

  return (
    <aside
      className={cn(
        // 基础样式
        "fixed inset-y-0 left-0 z-40",
        "flex flex-col",
        "border-r bg-background",
        // 宽度 - 移动端全屏，桌面端固定宽度
        "w-full sm:w-72",
        // 位置 - 在 header 下方
        "top-14",
        // 高度
        "h-[calc(100vh-3.5rem)]",
        // 过渡动画
        "transition-transform duration-300 ease-in-out",
        // 移动端滑入/滑出
        sidebarOpen ? "translate-x-0" : "-translate-x-full"
      )}
      style={{ maxWidth: SIDEBAR_WIDTH }}
    >
      <ScrollArea className="flex-1">
        <div className="p-4 space-y-4">
          {/* 词典列表 */}
          <section>
            <h3 className="mb-3 text-sm font-semibold text-foreground">
              词典列表
            </h3>
            <div className="space-y-1">
              {dictionaries.length === 0 ? (
                <p className="text-sm text-muted-foreground py-2">
                  没有发现词典，请将词典放入 content 目录
                </p>
              ) : (
                dictionaries.map((dict) => (
                  <label
                    key={dict.uuid}
                    htmlFor={dict.uuid}
                    className={cn(
                      "flex items-center gap-3 py-2 px-2 rounded-lg",
                      "cursor-pointer select-none",
                      "hover:bg-accent active:bg-accent/80",
                      "transition-colors"
                    )}
                  >
                    <Checkbox
                      id={dict.uuid}
                      checked={enabledDicts[dict.uuid] !== false}
                      onCheckedChange={(checked) =>
                        setDictEnabled(dict.uuid, checked === true)
                      }
                      className="flex-shrink-0"
                    />
                    <span
                      className="flex-1 text-sm truncate"
                      title={dict.title}
                    >
                      {dict.title}
                    </span>
                  </label>
                ))
              )}
            </div>
          </section>

          <Separator />

          {/* 历史记录 */}
          <section>
            <div className="flex items-center justify-between mb-3">
              <h3 className="text-sm font-semibold text-foreground">
                历史记录
              </h3>
              <div className="flex items-center gap-1">
                <Button
                  variant="ghost"
                  size="icon"
                  className="h-7 w-7"
                  onClick={() => window.open(api.getHistoryExportUrl())}
                  title="导出历史"
                >
                  <Download className="h-4 w-4" />
                </Button>
                <Button
                  variant="ghost"
                  size="icon"
                  className="h-7 w-7"
                  onClick={() => clearHistory.mutate()}
                  title="清空历史"
                >
                  <Trash2 className="h-4 w-4" />
                </Button>
              </div>
            </div>

            <div className="space-y-0.5">
              {history.length === 0 ? (
                <p className="text-sm text-muted-foreground py-2">
                  暂无历史记录
                </p>
              ) : (
                history.map((entry) => (
                  <Link
                    key={entry.word}
                    to={`/search/${encodeURIComponent(entry.word)}`}
                    onClick={handleHistoryClick}
                    className={cn(
                      "flex items-center justify-between gap-2",
                      "py-2 px-2 rounded-lg",
                      "hover:bg-accent active:bg-accent/80",
                      "transition-colors group"
                    )}
                  >
                    <span className="flex-1 text-sm truncate min-w-0">
                      {entry.word}
                    </span>
                    <span
                      className={cn(
                        "flex-shrink-0",
                        "text-xs text-muted-foreground",
                        "bg-secondary/80 px-2 py-0.5 rounded-full",
                        "tabular-nums"
                      )}
                    >
                      {entry.count}
                    </span>
                  </Link>
                ))
              )}
            </div>
          </section>
        </div>
      </ScrollArea>
    </aside>
  );
});
