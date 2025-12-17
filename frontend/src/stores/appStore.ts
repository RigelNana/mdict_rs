import { create } from 'zustand';
import { persist } from 'zustand/middleware';

interface AppState {
  // Search state
  searchWord: string;
  setSearchWord: (word: string) => void;

  // Theme
  darkMode: boolean;
  toggleDarkMode: () => void;

  // Dictionary settings
  enabledDicts: Record<string, boolean>;
  setDictEnabled: (uuid: string, enabled: boolean) => void;

  // UI state
  sidebarOpen: boolean;
  setSidebarOpen: (open: boolean) => void;
}

export const useAppStore = create<AppState>()(
  persist(
    (set) => ({
      // Search state
      searchWord: '',
      setSearchWord: (word) => set({ searchWord: word }),

      // Theme
      darkMode: false,
      toggleDarkMode: () => set((state) => {
        const newDarkMode = !state.darkMode;
        if (newDarkMode) {
          document.documentElement.classList.add('dark');
        } else {
          document.documentElement.classList.remove('dark');
        }
        return { darkMode: newDarkMode };
      }),

      // Dictionary settings
      enabledDicts: {},
      setDictEnabled: (uuid, enabled) => set((state) => ({
        enabledDicts: { ...state.enabledDicts, [uuid]: enabled }
      })),

      // UI state
      sidebarOpen: true,
      setSidebarOpen: (open) => set({ sidebarOpen: open }),
    }),
    {
      name: 'mdict-storage',
      partialize: (state) => ({
        darkMode: state.darkMode,
        enabledDicts: state.enabledDicts,
        sidebarOpen: state.sidebarOpen,
      }),
    }
  )
);
