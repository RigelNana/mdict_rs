import type { DictInfo, DictResult, HistoryEntry, SearchResult, SuggestResponse } from './types';

const API_BASE = '/api';

class ApiClient {
  private async fetch<T>(path: string, options?: RequestInit): Promise<T> {
    const response = await fetch(`${API_BASE}${path}`, {
      headers: {
        'Content-Type': 'application/json',
      },
      ...options,
    });

    if (!response.ok) {
      throw new Error(`API Error: ${response.status} ${response.statusText}`);
    }

    return response.json();
  }

  // Dictionary endpoints
  async listDictionaries(): Promise<DictInfo[]> {
    return this.fetch('/dictionaries');
  }

  async getDictionary(uuid: string): Promise<DictInfo> {
    return this.fetch(`/dict/${uuid}`);
  }

  async lookupWord(uuid: string, word: string): Promise<DictResult | null> {
    return this.fetch(`/dict/${uuid}/lookup/${encodeURIComponent(word)}`);
  }

  getResourceUrl(uuid: string, path: string): string {
    return `${API_BASE}/dict/${uuid}/resource/${path}`;
  }

  // Search endpoints
  async search(word: string, addToHistory = true): Promise<SearchResult> {
    const params = new URLSearchParams();
    if (!addToHistory) {
      params.set('history', 'false');
    }
    const query = params.toString();
    return this.fetch(`/search/${encodeURIComponent(word)}${query ? `?${query}` : ''}`);
  }

  async suggest(prefix: string, limit = 20): Promise<SuggestResponse> {
    return this.fetch(`/suggest/${encodeURIComponent(prefix)}?limit=${limit}`);
  }

  // History endpoints
  async getHistory(limit = 500): Promise<HistoryEntry[]> {
    return this.fetch(`/history?limit=${limit}`);
  }

  async clearHistory(): Promise<void> {
    await fetch(`${API_BASE}/history`, { method: 'DELETE' });
  }

  async deleteHistoryEntry(word: string): Promise<void> {
    await fetch(`${API_BASE}/history/${encodeURIComponent(word)}`, { method: 'DELETE' });
  }

  getHistoryExportUrl(): string {
    return `${API_BASE}/history/export`;
  }
}

export const api = new ApiClient();
