// The pages of the form errand: a quote in an email thread (Pigeon Mail), a quote as a PDF, and the vendor request
// form on Northbeam, a made-up procurement site.

import { FAV } from "../missions";
import { FavBadge, Icon } from "../icons";
import { flag, type ShowView } from "../view";

export function Inbox({ view }: { view: ShowView }) {
  const sel = !!flag(view, "inbox", "sel");
  return (
    <div className="ml">
      <div className="ml-head">
        <FavBadge fav={FAV.mail} size={28} />
        <b>Pigeon Mail</b>
        <span className="ml-search">
          <Icon name="search" size={16} /> Search mail
        </span>
      </div>
      <div className="ml-thread">
        <h3>Re: Printing quote for the spring catalog</h3>
        <div className="ml-msg">
          <i>JM</i>
          <div>
            <b>Jordan Mills</b> <small>Lakeside Print · Mon 10:14</small>
            <p>Thanks for the brief. For 5,000 copies, 48 pages, matte cover, our quote is below. Delivery in ten working days.</p>
            <p>
              Total for the job:{" "}
              <span className="ml-total" data-hot="ml-total" data-on={sel || undefined}>
                $4,910.00
              </span>
              , including delivery.
            </p>
            <p>Jordan</p>
          </div>
        </div>
      </div>
    </div>
  );
}

export function Quote({ view }: { view: ShowView }) {
  const at = Number(flag(view, "quote", "page") ?? 1);
  const sel = !!flag(view, "quote", "sel");
  return (
    <div className="pdf">
      <div className="pdf-bar">
        <b>quote_b.pdf</b>
        <span data-hot="pdf-page">{`${at} / 2`}</span>
        <span>100%</span>
      </div>
      <div className="pdf-view">
        <div className="pdf-sheet" data-page={at}>
          {at === 1 ? (
            <>
              <h3>Harbor Press</h3>
              <p>Quotation 2026-118 · Spring catalog</p>
              <p className="pdf-lines">
                5,000 copies · 48 pages + cover
                <br />
                170 gsm silk inner, 300 gsm matte cover
                <br />
                Saddle stitched, delivered to 1 address
              </p>
              <p>Prices and terms on the next page.</p>
            </>
          ) : (
            <>
              <h3>Prices</h3>
              <table>
                <tbody>
                  <tr>
                    <td>Printing and binding</td>
                    <td>$3,940.00</td>
                  </tr>
                  <tr>
                    <td>Proofs</td>
                    <td>$120.00</td>
                  </tr>
                  <tr>
                    <td>Delivery</td>
                    <td>$220.00</td>
                  </tr>
                  <tr className="pdf-sum">
                    <td>Total</td>
                    <td>
                      <span data-hot="pdf-total" data-on={sel || undefined}>
                        $4,280.00
                      </span>
                    </td>
                  </tr>
                </tbody>
              </table>
              <p>Valid for 30 days. Delivery in twelve working days.</p>
            </>
          )}
        </div>
      </div>
    </div>
  );
}

export function Vendor({ view }: { view: ShowView }) {
  const amount = String(flag(view, "vendor", "amount") ?? "");
  const file = !!flag(view, "vendor", "file");
  const focus = flag(view, "vendor", "focus");
  return (
    <div className="vr">
      <div className="vr-head">
        <FavBadge fav={FAV.north} size={28} />
        <b>Northbeam Procurement</b>
        <span>Requests</span>
        <span data-on>New vendor request</span>
      </div>
      <div className="vr-body">
        <h3>New vendor request</h3>
        <div className="vr-grid">
          <label>
            Vendor
            <span className="vr-input">Harbor Press</span>
          </label>
          <label>
            Cost center
            <span className="vr-input">Marketing · 4120</span>
          </label>
          <label>
            Amount (USD)
            <span className="vr-input" data-hot="vr-amount" data-focus={focus === "amount" || undefined}>
              <span>{amount}</span>
              {focus === "amount" && <i className="sw-caret" />}
            </span>
          </label>
          <label>
            Needed by
            <span className="vr-input">December 18, 2026</span>
          </label>
        </div>
        <label>
          Quote
          <span className="vr-drop" data-hot="vr-file" data-filled={file || undefined}>
            {file ? (
              <>
                <i>PDF</i>
                <span>
                  <b>quote_b.pdf</b>
                  <small>184 KB · attached</small>
                </span>
              </>
            ) : (
              <span>Choose a file or drop it here</span>
            )}
          </span>
        </label>
        <div className="vr-foot">
          <span className="vr-draft">Save draft</span>
          <span className="vr-submit">Submit request</span>
        </div>
      </div>
    </div>
  );
}
