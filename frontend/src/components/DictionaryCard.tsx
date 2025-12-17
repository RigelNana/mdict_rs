import { useState, useCallback, useRef, useEffect } from 'react';
import { ExternalLink, ChevronDown, ChevronUp } from 'lucide-react';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import { Button } from '@/components/ui/button';
import { Collapsible, CollapsibleContent, CollapsibleTrigger } from '@/components/ui/collapsible';
import type { DictResult } from '@/api/types';

interface DictionaryCardProps {
  result: DictResult;
  defaultOpen?: boolean;
}

export function DictionaryCard({ result, defaultOpen = true }: DictionaryCardProps) {
  const [isOpen, setIsOpen] = useState(defaultOpen);
  const contentRef = useRef<HTMLDivElement>(null);

  // Load dictionary CSS if available
  useEffect(() => {
    if (!result.css_url) return;

    const linkId = `dict-css-${result.uuid}`;
    if (document.getElementById(linkId)) return; // Already loaded

    const link = document.createElement('link');
    link.id = linkId;
    link.rel = 'stylesheet';
    link.href = result.css_url;
    document.head.appendChild(link);

    // Cleanup on unmount
    return () => {
      const existingLink = document.getElementById(linkId);
      if (existingLink) {
        existingLink.remove();
      }
    };
  }, [result.css_url, result.uuid]);

  // Handle clicks on special links
  const handleContentClick = useCallback((e: React.MouseEvent) => {
    const target = e.target as HTMLElement;
    
    // Handle sound links
    const soundUrl = target.closest('[data-sound-url]')?.getAttribute('data-sound-url');
    if (soundUrl) {
      e.preventDefault();
      const audio = new Audio(soundUrl);
      audio.play().catch(console.error);
      return;
    }

    // Handle entry links (navigate to another word)
    const entryUrl = target.closest('[data-entry-url]')?.getAttribute('data-entry-url');
    if (entryUrl) {
      e.preventDefault();
      // Extract word from URL and navigate
      const match = entryUrl.match(/\/lookup\/(.+)$/);
      if (match) {
        window.location.href = `/search/${match[1]}`;
      }
      return;
    }
  }, []);

  // Process content to enhance functionality
  useEffect(() => {
    if (!contentRef.current) return;

    // Add click handlers for sound buttons
    const soundLinks = contentRef.current.querySelectorAll('[data-sound-url]');
    soundLinks.forEach((link) => {
      const icon = document.createElement('span');
      icon.className = 'sound-btn ml-1';
      icon.innerHTML = '🔊';
      if (!link.querySelector('.sound-btn')) {
        link.appendChild(icon);
      }
    });
  }, [result.content]);

  return (
    <Card className="mb-4">
      <Collapsible open={isOpen} onOpenChange={setIsOpen}>
        <CardHeader className="py-3 px-4">
          <div className="flex items-center justify-between">
            <CardTitle className="text-base font-medium flex items-center gap-2">
              <span dangerouslySetInnerHTML={{ __html: result.title }} />
            </CardTitle>
            <div className="flex items-center gap-2">
              <Button
                variant="ghost"
                size="icon"
                className="h-8 w-8"
                onClick={() => window.open(`/dict/${result.uuid}`, '_blank')}
                title="在新窗口打开"
              >
                <ExternalLink className="h-4 w-4" />
              </Button>
              <CollapsibleTrigger asChild>
                <Button variant="ghost" size="icon" className="h-8 w-8">
                  {isOpen ? (
                    <ChevronUp className="h-4 w-4" />
                  ) : (
                    <ChevronDown className="h-4 w-4" />
                  )}
                </Button>
              </CollapsibleTrigger>
            </div>
          </div>
        </CardHeader>
        <CollapsibleContent>
          <CardContent className="pt-0 px-4 pb-4">
            <div
              ref={contentRef}
              className="dict-content"
              onClick={handleContentClick}
              dangerouslySetInnerHTML={{ __html: result.content }}
            />
          </CardContent>
        </CollapsibleContent>
      </Collapsible>
    </Card>
  );
}
