import { useState, useCallback, useRef, useEffect, memo } from 'react';
import { ExternalLink, ChevronDown, ChevronUp } from 'lucide-react';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import { Button } from '@/components/ui/button';
import { Collapsible, CollapsibleContent, CollapsibleTrigger } from '@/components/ui/collapsible';
import type { DictResult } from '@/api/types';

interface DictionaryCardProps {
  result: DictResult;
  defaultOpen?: boolean;
}

// 基础样式，用于 Shadow DOM 内部
const BASE_STYLES = `
  :host {
    display: block;
    font-family: system-ui, -apple-system, sans-serif;
    font-size: 0.875rem;
    line-height: 1.625;
    color: inherit;
  }
  
  * {
    box-sizing: border-box;
  }
  
  img {
    max-width: 100%;
    height: auto;
  }
  
  a {
    color: hsl(221.2 83.2% 53.3%);
    text-decoration: none;
  }
  
  a:hover {
    text-decoration: underline;
  }
  
  table {
    width: 100%;
    border-collapse: collapse;
    margin: 0.5rem 0;
  }
  
  td, th {
    border: 1px solid hsl(214.3 31.8% 91.4%);
    padding: 0.5rem;
  }
  
  .sound-btn {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 1.5rem;
    height: 1.5rem;
    border-radius: 9999px;
    background: hsl(221.2 83.2% 53.3% / 0.1);
    cursor: pointer;
    margin-left: 0.25rem;
  }
  
  .sound-btn:hover {
    background: hsl(221.2 83.2% 53.3% / 0.2);
  }
`;

// Shadow DOM 容器组件
function ShadowContent({ 
  html, 
  cssUrl, 
  onClick 
}: { 
  html: string; 
  cssUrl?: string;
  onClick: (e: React.MouseEvent) => void;
}) {
  const containerRef = useRef<HTMLDivElement>(null);
  const shadowRootRef = useRef<ShadowRoot | null>(null);

  useEffect(() => {
    if (!containerRef.current) return;
    
    // 创建 Shadow DOM（只创建一次）
    if (!shadowRootRef.current) {
      shadowRootRef.current = containerRef.current.attachShadow({ mode: 'open' });
    }
    
    const shadow = shadowRootRef.current;
    
    // 构建 Shadow DOM 内容
    let styles = `<style>${BASE_STYLES}</style>`;
    if (cssUrl) {
      styles += `<link rel="stylesheet" href="${cssUrl}">`;
    }
    
    shadow.innerHTML = `${styles}<div class="dict-content">${html}</div>`;
    
    // 添加 sound button 图标
    const soundLinks = shadow.querySelectorAll('[data-sound-url]');
    soundLinks.forEach((link) => {
      if (!link.querySelector('.sound-btn')) {
        const icon = document.createElement('span');
        icon.className = 'sound-btn';
        icon.innerHTML = '🔊';
        link.appendChild(icon);
      }
    });
    
  }, [html, cssUrl]);

  // 处理点击事件（需要在 shadow DOM 外层处理）
  const handleClick = useCallback((e: React.MouseEvent) => {
    const shadow = shadowRootRef.current;
    if (!shadow) return;
    
    // 获取 Shadow DOM 内的实际目标
    const composedPath = e.nativeEvent.composedPath();
    const target = composedPath[0] as HTMLElement;
    
    if (!target) return;
    
    // Handle sound links
    const soundElement = target.closest?.('[data-sound-url]');
    const soundUrl = soundElement?.getAttribute('data-sound-url');
    if (soundUrl) {
      e.preventDefault();
      const audio = new Audio(soundUrl);
      audio.play().catch(console.error);
      return;
    }

    // Handle entry links
    const entryElement = target.closest?.('[data-entry-url]');
    const entryUrl = entryElement?.getAttribute('data-entry-url');
    if (entryUrl) {
      e.preventDefault();
      const match = entryUrl.match(/\/lookup\/(.+)$/);
      if (match) {
        window.location.href = `/search/${match[1]}`;
      }
      return;
    }
  }, []);

  return (
    <div 
      ref={containerRef} 
      onClick={handleClick}
      style={{ minHeight: '1rem' }}
    />
  );
}

export const DictionaryCard = memo(function DictionaryCard({ result, defaultOpen = true }: DictionaryCardProps) {
  const [isOpen, setIsOpen] = useState(defaultOpen);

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
            <ShadowContent 
              html={result.content}
              cssUrl={result.css_url}
              onClick={() => {}}
            />
          </CardContent>
        </CollapsibleContent>
      </Collapsible>
    </Card>
  );
});
