// API response types

export interface DictInfo {
  uuid: string;
  title: string;
  description: string;
  enabled: boolean;
  logo: string;
}

export interface DictResult {
  uuid: string;
  title: string;
  content: string;
  enabled: boolean;
  css_url?: string;
}

export interface SearchResult {
  word: string;
  results: DictResult[];
  found: boolean;
}

export interface HistoryEntry {
  word: string;
  count: number;
  last_time: string;
}

export interface SuggestResponse {
  suggestions: string[];
}
