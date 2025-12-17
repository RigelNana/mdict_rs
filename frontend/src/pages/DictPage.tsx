import { useParams, useSearchParams } from 'react-router-dom';
import { Loader2 } from 'lucide-react';
import { useQuery } from '@tanstack/react-query';
import { api } from '@/api/client';
import { DictionaryCard } from '@/components/DictionaryCard';

export function DictPage() {
  const { uuid } = useParams<{ uuid: string }>();
  const [searchParams] = useSearchParams();
  const word = searchParams.get('word') || '';

  const { data: result, isLoading, error } = useQuery({
    queryKey: ['lookup', uuid, word],
    queryFn: () => api.lookupWord(uuid!, word),
    enabled: !!uuid && !!word,
  });

  if (!uuid) {
    return (
      <div className="flex items-center justify-center h-64">
        <p className="text-muted-foreground">请选择一个词典</p>
      </div>
    );
  }

  if (!word) {
    return (
      <div className="flex items-center justify-center h-64">
        <p className="text-muted-foreground">请输入要查询的单词</p>
      </div>
    );
  }

  if (isLoading) {
    return (
      <div className="flex items-center justify-center h-64">
        <Loader2 className="h-8 w-8 animate-spin text-primary" />
      </div>
    );
  }

  if (error) {
    return (
      <div className="flex items-center justify-center h-64">
        <p className="text-destructive">查询出错: {(error as Error).message}</p>
      </div>
    );
  }

  if (!result) {
    return (
      <div className="flex items-center justify-center h-64">
        <p className="text-muted-foreground">未找到 "{word}"</p>
      </div>
    );
  }

  return (
    <div className="max-w-4xl mx-auto">
      <h1 className="text-2xl font-bold mb-4">{word}</h1>
      <DictionaryCard result={result} defaultOpen={true} />
    </div>
  );
}
