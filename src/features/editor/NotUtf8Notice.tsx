/** In place of the text of a file that is not UTF-8. Showing a guess at it
 *  would write the guess over the file at the first save. */
export function NotUtf8Notice({ onTryAgain }: { readonly onTryAgain: () => void }) {
  return (
    <div className="editor-body">
      <section className="editor-body__notice" role="alert">
        <h2 className="editor-body__notice-title">This file isn't saved as UTF-8 text</h2>
        <p>Compose can only open UTF-8. Open the file in another app, save it as UTF-8, then try again. Compose has not changed it.</p>
        <button type="button" className="link-button" onClick={onTryAgain}>
          Try again
        </button>
      </section>
    </div>
  );
}
