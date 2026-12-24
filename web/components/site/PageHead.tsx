// The opening of an inner page: its one heading and a lead.
export default function PageHead({ title, lead }: { title: string; lead: string }) {
  return (
    <header className="head">
      <div className="wrap">
        <h1>{title}</h1>
        <p className="lead">{lead}</p>
      </div>
    </header>
  );
}
