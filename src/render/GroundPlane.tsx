export function GroundPlane({ size = 8000 }: { size?: number }) {
  return (
    <mesh rotation={[-Math.PI / 2, 0, 0]} position={[0, -0.07, 0]} receiveShadow userData={{ nonPickable: true }}>
      <planeGeometry args={[size, size]} />
      <meshStandardMaterial color="#b4ad9c" roughness={1} />
    </mesh>
  );
}
