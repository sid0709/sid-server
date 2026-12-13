import { hostOf, PRODUCTS, SAMPLE_PAGES, searchWords, TRIP_FIELDS, type PageKind } from "./demo";

// The web pages the previews show: made-up sites on reserved `.example` hosts, each in a look of its own, as real sites
// are. They lay themselves out by the width of the window or phone they are in (container queries in preview-pages.css).

type Props = {
  kind: Exclude<PageKind, "start">;
  address: string;
  /** How many of the booking form's fields Sid has filled in so far. */
  filled: number;
  onOpen: (address: string) => void;
};

export default function DemoPage({ kind, address, filled, onOpen }: Props) {
  return (
    <div className="pg" data-site={kind}>
      {kind === "coffee" && <Coffee />}
      {kind === "headphones" && <Headphones />}
      {kind === "trip" && <Trip filled={filled} />}
      {kind === "elsewhere" && <Elsewhere address={address} onOpen={onOpen} />}
    </div>
  );
}

function Coffee() {
  return (
    <article className="pg-article">
      <p className="pg-kicker">Brew guides · 6 min read</p>
      <h1>Pour-over coffee: a beginner&apos;s guide</h1>
      <p className="pg-lede">
        A cone, a kettle and three minutes are all it takes to make a cup that tastes of the beans, not the machine.
      </p>
      <div className="pg-hero" aria-hidden="true" />
      <h2>What you need</h2>
      <p>
        Use 15 g of freshly ground coffee for 250 g of water, a ratio of about 1:16. Grind it medium-fine, close to table
        salt. Heat the water to 93–96 °C: just off the boil.
      </p>
      <h2>The bloom</h2>
      <p>
        Pour 40 g of water over the grounds and wait 30 to 45 seconds. Fresh coffee releases carbon dioxide, and letting it
        escape first makes the rest of the extraction even.
      </p>
      <h2>The pour</h2>
      <p>
        Pour the rest slowly in small circles, keeping the level steady. The whole brew should take about three minutes;
        if it runs faster, grind finer next time.
      </p>
    </article>
  );
}

function Headphones() {
  return (
    <div className="pg-shop">
      <header className="pg-shop-head">
        <strong>shop.example</strong>
        <span>Audio · Headphones</span>
      </header>
      <h1>Noise-cancelling headphones compared</h1>
      <p className="pg-lede">Three over-ear pairs we tested on a long-haul flight and a week of commuting.</p>
      <div className="pg-products">
        {PRODUCTS.map((product, index) => (
          <section key={product.name} className="pg-product">
            <div className="pg-product-art" style={{ filter: `hue-rotate(${index * 70}deg)` }} aria-hidden="true" />
            <h2>{product.name}</h2>
            <p className="pg-stars">
              <span aria-hidden="true">{"★".repeat(Math.round(product.rating))}</span> {product.rating.toFixed(1)} ·{" "}
              {product.reviews.toLocaleString("en-US")} reviews
            </p>
            <p>{product.note}</p>
            <p className="pg-price">{product.price}</p>
          </section>
        ))}
      </div>
    </div>
  );
}

function Trip({ filled }: { filled: number }) {
  return (
    <div className="pg-trip">
      <div className="pg-trip-photo" aria-hidden="true">
        <span>Lisbon</span>
      </div>
      <div className="pg-trip-body">
        <h1>Book a weekend in Lisbon</h1>
        <p className="pg-lede">Two nights at Casa Alfama, $186 a night, breakfast included. Free cancellation until 48 hours before.</p>
        <form className="pg-form" onSubmit={(event) => event.preventDefault()}>
          {TRIP_FIELDS.map((field, index) => (
            <label key={field.id} data-filled={index < filled || undefined}>
              <span>{field.label}</span>
              <input readOnly tabIndex={-1} value={index < filled ? field.fill : ""} placeholder={field.label} />
            </label>
          ))}
          <button type="button" tabIndex={-1}>
            Book now
          </button>
        </form>
      </div>
    </div>
  );
}

function Elsewhere({ address, onOpen }: { address: string; onOpen: (address: string) => void }) {
  const host = hostOf(address);
  const words = searchWords(address);
  return (
    <div className="pg-elsewhere">
      <div className="pg-elsewhere-card">
        <h1>This preview doesn&apos;t load real sites</h1>
        <p>
          {words !== null ? (
            <>
              In Sid this would search the web for <strong>{words}</strong>.
            </>
          ) : (
            <>
              In Sid this tab would open <strong>{host || address}</strong>.
            </>
          )}{" "}
          Here you can try the sample pages instead:
        </p>
        <ul>
          {Object.values(SAMPLE_PAGES).map((page) => (
            <li key={page.address}>
              <button type="button" onClick={() => onOpen(page.address)}>
                {page.title}
              </button>
            </li>
          ))}
        </ul>
      </div>
    </div>
  );
}
