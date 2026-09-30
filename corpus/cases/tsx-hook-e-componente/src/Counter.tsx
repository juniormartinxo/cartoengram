import { useCounter } from './useCounter';

function Display(props: { value: number }) {
  return <span>{props.value}</span>;
}

export function Counter() {
  const value = useCounter(0);
  return <Display value={value} />;
}
