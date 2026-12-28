import React, { useState, useRef, useEffect, useId, useLayoutEffect } from 'react';
import { createPortal } from 'react-dom';
import { ChevronDown, Check } from 'lucide-react';
import clsx from 'clsx';
import { t } from '../i18n';
import { menuPlacement, type Placement } from './selectPlacement';

const MENU_MAX_HEIGHT = 240;

interface Option {
  value: string;
  label: string;
  /** Options with a group get a heading above the first of a run of the same group. */
  group?: string;
  /** The label's language, when it differs from the interface's (a language's own name). */
  lang?: string;
}

interface CustomSelectProps {
  value: string;
  onChange: (value: string) => void;
  options: (string | Option)[];
  placeholder?: string;
  className?: string;
  /** Which side of the trigger the menu opens on. */
  placement?: 'up' | 'down';
  size?: 'sm' | 'md';
  disabled?: boolean;
  'aria-label'?: string;
  'aria-labelledby'?: string;
  'aria-describedby'?: string;
}

export const CustomSelect: React.FC<CustomSelectProps> = ({
  value,
  onChange,
  options,
  placeholder = t('customSelect.placeholder'),
  className = '',
  placement = 'down',
  size = 'md',
  disabled = false,
  ...aria
}) => {
  const [isOpen, setIsOpen] = useState(false);
  const [activeIndex, setActiveIndex] = useState(-1);
  const containerRef = useRef<HTMLDivElement>(null);
  const triggerRef = useRef<HTMLButtonElement>(null);
  const listRef = useRef<HTMLDivElement>(null);
  const [spot, setSpot] = useState<Placement | null>(null);
  const listId = useId();

  const normalizedOptions: Option[] = options.map((opt) =>
    typeof opt === 'string' ? { value: opt, label: opt } : opt
  );

  const selectedIndex = normalizedOptions.findIndex((opt) => opt.value === value);
  const selectedOption = selectedIndex === -1 ? undefined : normalizedOptions[selectedIndex];

  useEffect(() => {
    if (!isOpen) return;
    const handleClickOutside = (event: MouseEvent) => {
      const target = event.target as Node;
      if (!containerRef.current?.contains(target) && !listRef.current?.contains(target)) {
        setIsOpen(false);
      }
    };
    // The menu is fixed to the viewport: it closes when the page scrolls or resizes under it.
    const close = (event: Event) => {
      if (event.type === 'scroll' && listRef.current?.contains(event.target as Node)) return;
      setIsOpen(false);
    };
    document.addEventListener('mousedown', handleClickOutside);
    window.addEventListener('scroll', close, true);
    window.addEventListener('resize', close);
    return () => {
      document.removeEventListener('mousedown', handleClickOutside);
      window.removeEventListener('scroll', close, true);
      window.removeEventListener('resize', close);
    };
  }, [isOpen]);

  useLayoutEffect(() => {
    const trigger = triggerRef.current;
    const list = listRef.current;
    if (!isOpen || !trigger || !list) return setSpot(null);
    const rect = trigger.getBoundingClientRect();
    setSpot(
      menuPlacement({
        trigger: rect,
        menuWidth: Math.max(rect.width, list.offsetWidth),
        menuHeight: Math.min(list.scrollHeight + 2, MENU_MAX_HEIGHT),
        viewportWidth: window.innerWidth,
        viewportHeight: window.innerHeight,
        preferred: placement,
        // The menu's end edge meets the trigger's: right in left-to-right text, left in right-to-left.
        align: getComputedStyle(trigger).direction === 'rtl' ? 'left' : 'right',
      })
    );
  }, [isOpen, placement, normalizedOptions.length]);

  useEffect(() => {
    if (!isOpen || activeIndex < 0) return;
    listRef.current
      ?.querySelector<HTMLElement>(`[data-index="${activeIndex}"]`)
      ?.scrollIntoView({ block: 'nearest' });
  }, [isOpen, activeIndex]);

  const openMenu = () => {
    setActiveIndex(selectedIndex === -1 ? 0 : selectedIndex);
    setIsOpen(true);
  };

  const choose = (index: number) => {
    const option = normalizedOptions[index];
    if (!option) return;
    onChange(option.value);
    setIsOpen(false);
    triggerRef.current?.focus();
  };

  const handleKeyDown = (e: React.KeyboardEvent) => {
    const count = normalizedOptions.length;
    if (!isOpen) {
      if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
        e.preventDefault();
        openMenu();
      }
      return;
    }

    // Type-ahead: a letter moves to the next option that starts with it.
    if (e.key.length === 1 && e.key !== ' ' && !e.ctrlKey && !e.metaKey && !e.altKey) {
      e.preventDefault();
      e.stopPropagation();
      const letter = e.key.toLocaleLowerCase();
      for (let step = 1; step <= count; step++) {
        const index = (activeIndex + step) % count;
        if (normalizedOptions[index].label.toLocaleLowerCase().startsWith(letter)) return setActiveIndex(index);
      }
      return;
    }

    if (e.key === 'Tab') {
      setIsOpen(false);
      return;
    }

    const handled = ['Escape', 'ArrowDown', 'ArrowUp', 'Home', 'End', 'Enter', ' '];
    if (!handled.includes(e.key)) return;
    // While the menu is open these keys belong to it: an enclosing dialog must not
    // close on Escape, and the player must not seek or change volume.
    e.preventDefault();
    e.stopPropagation();

    switch (e.key) {
      case 'Escape':
        setIsOpen(false);
        break;
      case 'ArrowDown':
        if (count > 0) setActiveIndex((i) => (i + 1) % count);
        break;
      case 'ArrowUp':
        if (count > 0) setActiveIndex((i) => (i - 1 + count) % count);
        break;
      case 'Home':
        setActiveIndex(0);
        break;
      case 'End':
        setActiveIndex(count - 1);
        break;
      default:
        choose(activeIndex);
    }
  };

  return (
    <div ref={containerRef} className={`relative inline-block ${className}`} onKeyDown={handleKeyDown}>
      <button
        ref={triggerRef}
        type="button"
        disabled={disabled}
        aria-haspopup="listbox"
        aria-expanded={isOpen}
        aria-controls={isOpen ? listId : undefined}
        aria-label={aria['aria-label']}
        aria-labelledby={aria['aria-labelledby']}
        aria-describedby={aria['aria-describedby']}
        aria-activedescendant={isOpen && activeIndex >= 0 ? `${listId}-${activeIndex}` : undefined}
        onClick={() => (isOpen ? setIsOpen(false) : openMenu())}
        className={clsx(
          'ui-select flex w-full min-w-[112px] items-center justify-between gap-2 rounded-md bg-bg-input px-3 text-[13px] font-medium text-text-primary cursor-pointer select-none transition-colors hover:bg-ink/10 disabled:opacity-40 disabled:pointer-events-none',
          size === 'sm' ? 'h-8' : 'h-9'
        )}
      >
        <span className="truncate" lang={selectedOption?.lang} title={selectedOption?.label}>
          {selectedOption ? selectedOption.label : placeholder}
        </span>
        <ChevronDown aria-hidden="true" className="h-4 w-4 flex-shrink-0 text-text-muted" />
      </button>

      {isOpen && createPortal(
        <div
          ref={listRef}
          id={listId}
          role="listbox"
          style={{
            position: 'fixed',
            top: spot?.top ?? 0,
            left: spot?.left ?? 0,
            maxHeight: spot?.maxHeight ?? MENU_MAX_HEIGHT,
            width: triggerRef.current?.offsetWidth,
            visibility: spot ? 'visible' : 'hidden',
          }}
          className="ui-menu z-[1000] min-w-[160px] overflow-y-auto rounded-xl border border-border-strong bg-bg-elevated p-1 shadow-pop animate-fade-in"
        >
          {normalizedOptions.map((opt, index) => {
            const isSelected = opt.value === value;
            const heading =
              opt.group && opt.group !== normalizedOptions[index - 1]?.group ? opt.group : null;
            return (
              <React.Fragment key={opt.value}>
                {heading && (
                  <div
                    role="presentation"
                    className="px-3 pb-1 pt-2 text-[11px] font-semibold uppercase tracking-wider text-text-muted select-none"
                  >
                    {heading}
                  </div>
                )}
                <div
                  id={`${listId}-${index}`}
                  role="option"
                  aria-selected={isSelected}
                  data-index={index}
                  onClick={() => choose(index)}
                  onMouseMove={() => setActiveIndex(index)}
                  className={clsx(
                    'flex h-8 items-center justify-between gap-2 rounded-md px-3 text-[13px] cursor-pointer select-none',
                    isSelected
                      ? 'font-medium text-accent-300'
                      : index === activeIndex
                      ? 'text-text-primary'
                      : 'text-text-secondary',
                    index === activeIndex && 'bg-ink/10'
                  )}
                >
                  <span className="truncate" lang={opt.lang}>
                    {opt.label}
                  </span>
                  {isSelected && <Check aria-hidden="true" className="h-4 w-4 flex-shrink-0" />}
                </div>
              </React.Fragment>
            );
          })}
        </div>,
        document.body
      )}
    </div>
  );
};

export default CustomSelect;
