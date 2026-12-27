import { useEffect, useRef, useState, type RefObject } from "react";

import { testPageChanged, type Rect } from "./ipc";

/** Doctor clicks, types and scrolls here. Keep the labels in step with doctor/controls.rs. */
export function TestWindow() {
  const button = useRef<HTMLButtonElement>(null);
  const field = useRef<HTMLInputElement>(null);
  const slider = useRef<HTMLInputElement>(null);
  const list = useRef<HTMLDivElement>(null);
  const [focused, setFocused] = useState(() => document.hasFocus());
  const [clicks, setClicks] = useState(0);
  const [doubleClicks, setDoubleClicks] = useState(0);
  const [text, setText] = useState("");
  const [sliderValue, setSliderValue] = useState(0);
  const [scrolled, setScrolled] = useState(0);

  useEffect(() => {
    const update = () => {
      setFocused(document.hasFocus());
    };
    window.addEventListener("focus", update);
    window.addEventListener("blur", update);
    return () => {
      window.removeEventListener("focus", update);
      window.removeEventListener("blur", update);
    };
  }, []);

  useEffect(() => {
    void testPageChanged({
      button: place(button),
      field: place(field),
      slider: place(slider),
      list: place(list),
      focused,
      clicks,
      doubleClicks,
      text,
      sliderValue,
      scrolled,
    });
  }, [focused, clicks, doubleClicks, text, sliderValue, scrolled]);

  const input =
    "mt-1 block w-full rounded-md border border-neutral-400 bg-transparent px-3 py-1.5 dark:border-neutral-500";
  return (
    <main className="space-y-4 p-6 text-sm">
      <h1 className="font-medium">Sky-Dev is testing itself. Please don’t touch anything.</h1>
      <button
        ref={button}
        type="button"
        className="rounded-md bg-teal-700 px-4 py-2 text-white"
        onClick={() => {
          setClicks((count) => count + 1);
        }}
        onDoubleClick={() => {
          setDoubleClicks((count) => count + 1);
        }}
      >
        Press me
      </button>
      <label className="block">
        Text
        <input
          ref={field}
          className={input}
          spellCheck={false}
          autoComplete="off"
          value={text}
          onChange={(event) => {
            setText(event.target.value);
          }}
        />
      </label>
      <label className="block">
        Password
        <input
          type="password"
          className={input}
          autoComplete="off"
          defaultValue="never-read-this"
        />
      </label>
      <label className="block">
        Slider
        <input
          ref={slider}
          type="range"
          className="mt-1 block w-full"
          value={sliderValue}
          onChange={(event) => {
            setSliderValue(event.target.valueAsNumber);
          }}
        />
      </label>
      <div
        ref={list}
        className="h-20 overflow-y-scroll rounded-md border border-neutral-400 px-3 dark:border-neutral-500"
        onScroll={(event) => {
          setScrolled(event.currentTarget.scrollTop);
        }}
      >
        {Array.from({ length: 30 }, (_, index) => (
          <p key={index}>Line {index + 1}</p>
        ))}
      </div>
    </main>
  );
}

function place(element: RefObject<Element | null>): Rect {
  const { x, y, width, height } = element.current?.getBoundingClientRect() ?? new DOMRect();
  return { x, y, width, height };
}
