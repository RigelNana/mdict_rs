import { useQuery, useMutation, useQueryClient } from '@tanstack/react-query';
import { api } from '@/api/client';
import type { HistoryEntry } from '@/api/types';

export function useHistory(limit = 500) {
  return useQuery<HistoryEntry[]>({
    queryKey: ['history', limit],
    queryFn: () => api.getHistory(limit),
    staleTime: 1000 * 30, // 30 seconds
  });
}

export function useClearHistory() {
  const queryClient = useQueryClient();

  return useMutation({
    mutationFn: () => api.clearHistory(),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['history'] });
    },
  });
}

export function useDeleteHistoryEntry() {
  const queryClient = useQueryClient();

  return useMutation({
    mutationFn: (word: string) => api.deleteHistoryEntry(word),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['history'] });
    },
  });
}
