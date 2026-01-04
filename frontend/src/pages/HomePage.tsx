import { useParams, useSearchParams } from 'react-router-dom';
import { Loader2 } from 'lucide-react';
import { useSearch } from '@/hooks/useSearch';
import { DictionaryCard } from '@/components/DictionaryCard';
import { useMemo } from 'react';

export function HomePage() {
  const params = useParams<{ word?: string }>();
  const [searchParams] = useSearchParams();
  
  // Memoize the word to prevent unnecessary re-renders
  const word = useMemo(() => {
    return params.word || searchParams.get('word') || '';
  }, [params.word, searchParams]);

  const { data, isLoading, error, isFetching } = useSearch(word);

  if (!word) {
    return (
      <div className="flex flex-col items-center justify-center min-h-[60vh] text-center p-8">
        <h1 className="text-2xl font-bold mb-4">欢迎使用 MDict</h1>
        <p className="text-muted-foreground max-w-md">
          在上方搜索框输入要查询的单词，支持多词典同时查询。
        </p>
        <div className="mt-8 text-sm text-muted-foreground">
          <p>快捷键提示:</p>
          <ul className="mt-2 space-y-1">
            <li><kbd className="px-2 py-1 bg-muted rounded">Enter</kbd> 搜索</li>
            <li><kbd className="px-2 py-1 bg-muted rounded">↑</kbd> <kbd className="px-2 py-1 bg-muted rounded">↓</kbd> 选择建议</li>
            <li><kbd className="px-2 py-1 bg-muted rounded">Esc</kbd> 关闭建议</li>
          </ul>
        </div>
      </div>
    );
  }

  if (isLoading) {
    return (
      <div className="flex items-center justify-center min-h-[40vh]">
        <Loader2 className="h-8 w-8 animate-spin text-primary" />
      </div>
    );
  }

  if (error) {
    return (
      <div className="flex items-center justify-center min-h-[40vh]">
        <p className="text-destructive">查询出错: {error.message}</p>
      </div>
    );
  }

  if (!data?.found) {
    return (
      <div className="flex flex-col items-center justify-center min-h-[40vh] text-center">
        <p className="text-xl text-muted-foreground mb-2">未找到 "{word}"</p>
        <p className="text-sm text-muted-foreground">请检查拼写或尝试其他关键词</p>
      </div>
    );
  }

  return (
    <div className="max-w-4xl mx-auto">
      <div className="flex items-center gap-2 mb-4">
        <h1 className="text-2xl font-bold">{word}</h1>
        {isFetching && <Loader2 className="h-4 w-4 animate-spin text-muted-foreground" />}
      </div>
      
      <div className="space-y-4">
        {data.results.map((result, index) => (
          <DictionaryCard
            key={result.uuid}
            result={result}
            defaultOpen={index < 3} // Only expand first 3 by default
          />
        ))}
      </div>
    </div>
  );
}
