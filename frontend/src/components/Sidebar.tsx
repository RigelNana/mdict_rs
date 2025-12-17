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

export function Sidebar() {
  const { sidebarOpen, enabledDicts, setDictEnabled } = useAppStore();
  const { data: dictionaries = [] } = useDictionaries();
  const { data: history = [] } = useHistory(100);
  const clearHistory = useClearHistory();

  return (
    <aside
      className={cn(
        "fixed left-0 top-14 z-40 h-[calc(100vh-3.5rem)] w-72 border-r bg-background transition-transform duration-300",
        sidebarOpen ? "translate-x-0" : "-translate-x-full",
        "md:translate-x-0"
      )}
    >
      <ScrollArea className="h-full py-4">
        {/* Dictionaries section */}
        <div className="px-4">
          <h3 className="mb-2 text-sm font-semibold">词典列表</h3>
          <div className="space-y-1">
            {dictionaries.length === 0 ? (
              <p className="text-sm text-muted-foreground py-2">
                没有发现词典，请将词典放入 content 目录
              </p>
            ) : (
              dictionaries.map((dict) => (
                <div
                  key={dict.uuid}
                  className="flex items-center gap-2 py-1.5 px-2 rounded-md hover:bg-accent"
                >
                  <Checkbox
                    id={dict.uuid}
                    checked={enabledDicts[dict.uuid] !== false}
                    onCheckedChange={(checked) =>
                      setDictEnabled(dict.uuid, checked === true)
                    }
                  />
                  <label
                    htmlFor={dict.uuid}
                    className="flex-1 text-sm cursor-pointer truncate"
                    title={dict.title}
                  >
                    {dict.title}
                  </label>
                </div>
              ))
            )}
          </div>
        </div>

        <Separator className="my-4" />

        {/* History section */}
        <div className="px-4">
          <div className="flex items-center justify-between mb-2">
            <h3 className="text-sm font-semibold">历史记录</h3>
            <div className="flex gap-1">
              <Button
                variant="ghost"
                size="icon"
                className="h-6 w-6"
                onClick={() => window.open(api.getHistoryExportUrl())}
                title="导出历史"
              >
                <Download className="h-3.5 w-3.5" />
              </Button>
              <Button
                variant="ghost"
                size="icon"
                className="h-6 w-6"
                onClick={() => clearHistory.mutate()}
                title="清空历史"
              >
                <Trash2 className="h-3.5 w-3.5" />
              </Button>
            </div>
          </div>

          <div className="space-y-0.5">
            {history.length === 0 ? (
              <p className="text-sm text-muted-foreground py-2">暂无历史记录</p>
            ) : (
              history.map((entry) => (
                <Link
                  key={entry.word}
                  to={`/search/${encodeURIComponent(entry.word)}`}
                  className="history-item"
                >
                  <span className="truncate text-sm">{entry.word}</span>
                  <span className="text-xs text-muted-foreground bg-secondary px-1.5 py-0.5 rounded-full">
                    {entry.count}
                  </span>
                </Link>
              ))
            )}
          </div>
        </div>
      </ScrollArea>
    </aside>
  );
}
