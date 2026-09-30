function Grid() {
  return <div>grid</div>;
}

function List() {
  return <ul />;
}

export function Gallery(props: { compact: boolean }) {
  const View = props.compact ? List : Grid;
  return <View />;
}
