/**
 * "Learn more": opens a section of the user guide in the browser (CD-414).
 * A button, not a link: in the desktop app a link would load the website
 * inside ClueDiff's own window. `topic` tells screen readers which of the
 * panel's several "Learn more" it is.
 */
export function LearnMore({ topic, onOpen }: { topic: string; onOpen: () => void }) {
  return (
    <button
      type="button"
      className="link-button learn-more"
      aria-label={`Learn more about ${topic}, in the guide`}
      onClick={onOpen}
    >
      Learn more
    </button>
  );
}
