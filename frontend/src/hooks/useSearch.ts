import { useQuery, useQueryClient } from '@tanstack/react-query';
import { api } from '@/api/client';
import type { SearchResult, SuggestResponse } from '@/api/types';

export function useSearch(word: string, enabled = true) {
  const queryClient = useQueryClient();

  return useQuery<SearchResult>({
    queryKey: ['search', word],
    queryFn: async () => {
      const result = await api.search(word);
      // Invalidate history cache after successful search
      if (result.found) {
        queryClient.invalidateQueries({ queryKey: ['history'] });
      }
      return result;
    },
    enabled: enabled && word.trim().length > 0,
    staleTime: 1000 * 60 * 5, // 5 minutes
  });
}

export function useSuggestions(prefix: string, limit = 20) {
  return useQuery<SuggestResponse>({
    queryKey: ['suggest', prefix, limit],
    queryFn: () => api.suggest(prefix, limit),
    enabled: prefix.trim().length >= 1,
    staleTime: 1000 * 60 * 2, // 2 minutes
  });
}
