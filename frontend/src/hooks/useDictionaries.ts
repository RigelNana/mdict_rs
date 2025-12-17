import { useQuery } from '@tanstack/react-query';
import { api } from '@/api/client';
import type { DictInfo } from '@/api/types';

export function useDictionaries() {
  return useQuery<DictInfo[]>({
    queryKey: ['dictionaries'],
    queryFn: () => api.listDictionaries(),
    staleTime: 1000 * 60 * 10, // 10 minutes
  });
}

export function useDictionary(uuid: string) {
  return useQuery<DictInfo>({
    queryKey: ['dictionary', uuid],
    queryFn: () => api.getDictionary(uuid),
    enabled: !!uuid,
  });
}
