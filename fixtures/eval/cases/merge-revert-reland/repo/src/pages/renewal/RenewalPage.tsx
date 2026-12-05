import { RenewalForm } from "./RenewalForm";
import { RenewalSummary } from "./RenewalSummary";
import "./renewal.css";

export function RenewalPage({ packageId }: { packageId: string }) {
  return (
    <main className="renewal-layout">
      <section className="renewal-form-wrap">
        <h1>Renew ad package</h1>
        <RenewalForm packageId={packageId} />
      </section>
      <aside className="renewal-summary">
        <RenewalSummary packageId={packageId} />
      </aside>
    </main>
  );
}
