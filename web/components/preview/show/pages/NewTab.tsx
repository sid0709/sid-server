// Sid's new tab page as the show opens on it: the date and time, the greeting, and the field that searches or asks.

import { FAV } from "../missions";
import { FavBadge, Icon } from "../icons";

export function NewTab() {
  return (
    <div className="ntp">
      <small>Tuesday, December 1</small>
      <b className="ntp-clock">9:12</b>
      <h3>Good morning, Emily.</h3>
      <div className="ntp-field">
        <Icon name="search" size={17} />
        <span>Search or enter an address</span>
      </div>
      <div className="ntp-shortcuts">
        {[
          ["Pigeon Mail", FAV.mail],
          ["Daybook", FAV.cal],
          ["Gridline", FAV.sheet],
          ["Skyhop", FAV.skyhop],
        ].map(([name, fav]) => (
          <span key={name as string}>
            <i>
              <FavBadge fav={fav as typeof FAV.mail} size={26} />
            </i>
            {name as string}
          </span>
        ))}
      </div>
    </div>
  );
}
