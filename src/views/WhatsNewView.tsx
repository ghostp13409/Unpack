import { APP_VERSION, WHATS_NEW } from "../lib/whatsNew";

/** What changed in each version, in plain words. Opening it clears the dot on the rail. */
export function WhatsNewView() {
  return (
    <div className="page stable">
      <div className="page-inner">
        <header className="page-header">
          <div>
            <h1>What's new</h1>
            <div className="page-sub">You have version {APP_VERSION}.</div>
          </div>
        </header>
        {WHATS_NEW.map((entry) => (
          <section className="wn-version" key={entry.version}>
            <div className="home-label">Version {entry.version}</div>
            <div className="card">
              {entry.items.map((item) => (
                <div className="wn-item" key={item.title}>
                  <h3>{item.title}</h3>
                  <p>{item.text}</p>
                </div>
              ))}
            </div>
          </section>
        ))}
      </div>
    </div>
  );
}
