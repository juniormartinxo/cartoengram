export default function Card(props: { children: unknown }) {
  return <section>{props.children as any}</section>;
}
